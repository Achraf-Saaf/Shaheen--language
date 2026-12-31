//! MIR to IR Conversion Module

//! This module translates MIR (Mid-level Intermediate Representation) to LLVM IR.

//! This is the final step before generating executable code.

use crate::mir::*;

fn integer_ir_width(ty: &str) -> Option<u32> {
    ty.strip_prefix('i')?.parse().ok()
}

fn is_integer_ir_type(ty: &str) -> bool {
    integer_ir_width(ty).is_some()
}

/// LLVM opcode that widens an integer VALUE of `src` to a wider width.
///
/// Shahin integers (`عدد`, `عدد32`, `عدد64`) are signed two's-complement, so a
/// widening must be `sext`: a `zext` turned `-1` (an `عدد32`) into 4294967295
/// when it reached an `عدد` slot or met a 64-bit comparison operand. Booleans
/// (`i1`) and bytes (`i8`) widen with `zext`, as the assignment path already
/// does.
fn integer_widen_op(src: &str) -> &'static str {
    if src == "i1" || src == "i8" {
        "zext"
    } else {
        "sext"
    }
}

/// Is `name` the base name of the builtin Result type (`نتيجه` / `result`)?
///
/// `normalize_arabic_name` folds the final haa (U+0647) to taa-marbuta
/// (U+0629), so the normalized spelling is the taa-marbuta form. The two
/// spellings ARE different byte sequences: comparing a normalized name to a
/// literal ending in haa can never succeed, which silently disabled the
/// canonical `{ {ok,err}, i1 }` layout special cases (drop glue and entry
/// null-init both fell through to the generic blanket).
fn is_builtin_result_type_name(name: &str) -> bool {
    let normalized = crate::trait_checker::normalize_arabic_name(name);
    matches!(normalized.as_str(), "نتيجه" | "نتيجة" | "result" | "Result")
}

/// True when any function in the module calls `symbol` directly.
fn module_calls_symbol(functions: &[MirFunction], symbol: &str) -> bool {
    functions.iter().any(|function| {
        function.blocks.iter().any(|block| match &block.terminator {
            Terminator::Call { func, .. } | Terminator::TailCall { func, .. } => matches!(
                func,
                Operand::Constant(_, Constant::String(name)) if name == symbol
            ),
            _ => false,
        })
    })
}

use crate::name_sanitizer::NameSanitizer;

use crate::runtime_abi::{RuntimeAbiRegistry, RuntimeAbiVerifier};

use crate::semantic::ShahinType;

use crate::semantic_arena::{ArenaTypeKind, CanonicalOptResInfo, SemanticArena};

use std::collections::HashMap;

/// Context for MIR-to-IR conversion

pub struct MirToIr<'a> {
    /// Map from LocalId to LLVM value
    locals: HashMap<LocalId, IrValue>,

    /// Map from LocalId to LLVM type string
    local_types: HashMap<LocalId, String>,

    /// Map from LocalId to ShahinType (for recursive struct drops)
    local_shahin_types: HashMap<LocalId, ShahinType>,

    /// Fail generation on a MIR local whose `TypeId` the arena cannot resolve.
    require_resolved_local_types: bool,

    /// Number of locals whose `TypeId` the arena could not describe (metadata;
    /// the emitter falls back to the legacy width for them).
    unresolved_local_types: usize,

    /// Global string constants to emit
    global_strings: Vec<(String, String)>, // (name, value)

    /// Semantic arena for canonical type resolution
    type_arena: &'a SemanticArena,

    /// Current function name
    _current_function: Option<String>,

    /// Current function's return type
    current_return_type: String,

    /// Whether the current function uses sret (struct return pointer)
    current_func_uses_sret: bool,

    /// Module name
    module_name: String,

    /// Generated IR lines
    ir_lines: Vec<String>,

    /// Next available register number
    next_reg: usize,

    /// Controlled backend error (if any) encountered during generation
    backend_error: Option<String>,

    /// Track which locals are function parameters (should not be freed)
    param_locals: std::collections::HashSet<LocalId>,

    /// Read/liveness facts for the current function (see `LocalReadFacts`).
    /// Used to decide whether a compiler temporary consumed by a struct
    /// literal is dead afterwards, so its ownership can be transferred to the
    /// aggregate.
    local_read_facts: Option<LocalReadFacts>,

    /// Position of the block/instruction currently being lowered, used to
    /// answer "is this temporary read again on any path from here?".
    current_block_idx: usize,
    current_stmt_idx: usize,

    /// Locals that only alias caller memory (a field of a by-value parameter
    /// whose type has no deep-copy implementation). They are never dropped and
    /// cannot be installed into an owned destination.
    caller_borrow_locals: std::collections::HashSet<LocalId>,

    /// Function return types for external function handling
    function_return_types: HashMap<String, ShahinType>,

    /// Declared LLVM parameter types per sanitized function symbol, used to
    /// insert explicit casts at call boundaries (e.g. عدد32 -> عدد64).
    function_param_types: HashMap<String, Vec<String>>,

    /// Runtime ABI registry for verification
    runtime_abi_registry: Option<RuntimeAbiRegistry>,
}

/// LLVM IR value representation

#[derive(Debug, Clone)]

pub enum IrValue {
    /// Register (%)
    Register(usize),

    /// Global variable (@)
    Global(String),

    /// Constant
    Constant(ConstantValue),
}

/// Constant value

#[derive(Debug, Clone)]

pub enum ConstantValue {
    Int(i64),

    Float(f64),

    Bool(bool),

    String(String),
}

/// Per-function read/liveness facts used to decide whether an ownership
/// transfer out of a compiler temporary destroys nothing a later instruction
/// can observe.
#[derive(Debug, Clone, Default)]
struct LocalReadFacts {
    /// Every read mention of a local, as (block position, statement position;
    /// terminator reads use the instruction count as their position). Drops
    /// and storage markers are not reads.
    locations: HashMap<LocalId, Vec<(usize, usize)>>,
    /// Locals the MIR declares without a source name (compiler temporaries).
    unnamed: std::collections::HashSet<LocalId>,
    /// CFG successors, indexed by block position.
    successors: Vec<Vec<usize>>,
    /// Block id → block position.
    index_of: HashMap<usize, usize>,
}

/// One struct field as the backend must address it, decided by the single layout
/// authority (`resolve_field_shape`, AO-STRUCT-LAYOUT-01).
///
/// `gep_indices` is the chain after the mandatory leading `i32 0`; `slot` is the
/// flat field index the ownership bookkeeping (null-on-move, deep clone) walks,
/// so index and type come from one resolution and cannot disagree.
struct ResolvedField {
    gep_indices: Vec<u32>,
    slot: usize,
    ir_type: String,
    shahin_type: Option<ShahinType>,
}

impl<'a> MirToIr<'a> {
    /// Create a new MIR-to-IR converter

    pub fn new(module_name: &str, type_arena: &'a SemanticArena) -> Self {
        Self {
            locals: HashMap::new(),

            local_types: HashMap::new(),

            local_shahin_types: HashMap::new(),

            require_resolved_local_types: false,

            unresolved_local_types: 0,

            global_strings: Vec::new(),

            type_arena,

            _current_function: None,

            current_return_type: "i32".to_string(),

            current_func_uses_sret: false,

            module_name: module_name.to_string(),

            ir_lines: Vec::new(),

            next_reg: 0,

            backend_error: None,

            param_locals: std::collections::HashSet::new(),

            local_read_facts: None,

            current_block_idx: 0,

            current_stmt_idx: 0,

            caller_borrow_locals: std::collections::HashSet::new(),

            function_return_types: HashMap::new(),

            function_param_types: HashMap::new(),

            runtime_abi_registry: Some(crate::runtime_abi::create_default_registry()),
        }
    }

    /// Set the runtime ABI registry for verification

    pub fn with_runtime_abi_registry(mut self, registry: &'a RuntimeAbiRegistry) -> Self {
        self.runtime_abi_registry = Some(registry.clone());

        self
    }

    /// Get the current function's return type

    fn get_current_function_return_type(&self) -> String {
        self.current_return_type.clone()
    }

    /// Set the current function's return type

    fn set_current_function_return_type(&mut self, ret_type: String) {
        self.current_return_type = ret_type;
    }

    /// Consistent name sanitization helper used by ALL parts of the codegen.

    /// Avoids double-prefixing (`w_w_...`) by skipping sanitization for names

    /// that are already sanitized (`w_`), internal (`shahin_`) or LLVM intrinsics (`print_`, `read_`).

    fn sanitize_name(&self, raw: &str) -> String {
        if raw.starts_with("w_")
            || raw.starts_with("shahin_")
            || raw.starts_with("print_")
            || raw.starts_with("read_")
        {
            raw.to_string()
        } else {
            NameSanitizer::sanitize(raw)
        }
    }

    /// LLVM parameter types for a callee symbol (`name` without `@`).
    ///
    /// Checks emitted `declare` lines first (std runtime, builtins, C-bound
    /// externs), then the MIR function signatures collected for this module.
    /// Returns an empty vector when the signature cannot be determined, so
    /// the caller leaves the arguments unchanged.
    fn call_param_ir_types(&self, name: &str, expected_arity: usize) -> Vec<String> {
        for line in &self.ir_lines {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("declare ") else {
                continue;
            };
            let Some(at) = rest.find('@') else {
                continue;
            };
            let after = &rest[at + 1..];
            let Some(open) = after.find('(') else {
                continue;
            };
            if &after[..open] != name {
                continue;
            }
            let Some(close) = after.rfind(')') else {
                continue;
            };
            let params = &after[open + 1..close];
            if params.contains('{') {
                break;
            }
            let types: Vec<String> = if params.trim().is_empty() {
                Vec::new()
            } else {
                params.split(',').map(|p| p.trim().to_string()).collect()
            };
            return types;
        }
        if let Some(types) = self.function_param_types.get(name) {
            if types.len() == expected_arity {
                return types.clone();
            }
        }
        // Internal Arabic print wrapper emitted by add_stdlib_implementations.
        // It has a `define`, not a `declare`, so it is not seen above.
        if name == "w_x627x637x628x639_x639x62fx62f" && expected_arity == 1 {
            return vec!["i64".to_string()];
        }
        Vec::new()
    }

    /// F1: declared LLVM return type for a C-bound extern symbol, keyed by
    /// the exact C symbol (semantic return-type map, else the `declare` line).
    fn declared_call_return_ir(&self, name: &str) -> Option<String> {
        if let Some(ty) = self.function_return_types.get(name) {
            return Some(self.shahin_type_to_ir(ty));
        }
        for line in &self.ir_lines {
            let trimmed = line.trim();
            let Some(rest) = trimmed.strip_prefix("declare ") else {
                continue;
            };
            let Some(at) = rest.find('@') else {
                continue;
            };
            let after = &rest[at + 1..];
            let Some(open) = after.find('(') else {
                continue;
            };
            if &after[..open] != name {
                continue;
            }
            return Some(rest[..at].trim().to_string());
        }
        None
    }

    /// Determine if a function that returns a struct should use sret (struct return pointer).

    /// On x86-64 Windows (MSVC ABI), structs > 8 bytes use sret.

    /// On x86-64 System V, structs > 16 bytes use sret.

    /// We conservatively use sret for all struct returns to ensure correctness

    /// across both ABIs. LLVM will optimize small structs into registers when appropriate.

    fn should_use_sret(&self, mir: &MirFunction) -> bool {
        mir.returns_struct
    }

    /// Generate IR from MIR functions

    pub fn generate_ir(&mut self, functions: &[MirFunction]) -> Result<String, String> {
        self.prime_local_shahin_types(functions);

        // TypeVar Flow Audit: MIR Construction

        use crate::typevar_audit;

        let total_mir_typevars = 0;

        for func in functions {
            for _local in &func.locals {

                // Skip MIR audit for now - need to convert TypeId to ShahinType

                // This requires access to the type arena's internal structure

                // For now, we'll rely on LLVM IR audit to catch TypeVars
            }
        }

        let mir_audit = typevar_audit::TypeVarAuditResult {
            stage: "MIR Construction".to_string(),

            typevar_count: total_mir_typevars,

            typevar_ids: vec![],
        };

        mir_audit.log();

        // Validate INV-MD40 at MIR stage

        typevar_audit::validate_inv_md40("MIR Construction", total_mir_typevars);

        // M-3: Verify all MethodOrigin::TraitBound entries have been consumed

        debug_assert!(

            functions.iter().all(|f| f.method_origins.values().all(|o| matches!(o, MethodOrigin::Struct(_)))),

            "[M-3] MethodOrigin::TraitBound found in final MIR — patch_trait_bound_calls must consume all trait-bound origins before IR generation"

        );

        // Start module

        self.ir_lines
            .push(format!("; Module: {}", self.module_name));

        self.ir_lines
            .push(format!("source_filename = \"{}\"", self.module_name));

        self.ir_lines.push(String::new());

        // Add struct definitions

        self.add_struct_definitions();

        // Add function declarations for standard library functions

        self.add_std_functions();

        // F1: emit `declare` for each referenced C-bound extern symbol.
        self.add_c_extern_declarations();

        self.add_memory_api_declarations(functions);
        self.add_b31_runtime_declarations(functions);

        // Add implementations for Arabic stdlib functions

        self.add_stdlib_implementations();

        // Generate each function (this populates global_strings)

        // Record each MIR function's parameter IR types so call sites can
        // coerce arguments to the callee's declared ABI (e.g. i32 -> i64).
        self.function_param_types.clear();
        for func in functions {
            if let Some(ref name) = func.name {
                let params: Vec<String> = func
                    .locals
                    .iter()
                    .take(func.param_count)
                    .map(|local| self.mir_type_to_ir(local.ty))
                    .collect();
                self.function_param_types
                    .insert(self.sanitize_name(name), params);
            }
        }

        // When there are duplicate function names, keep the best one:

        // prefer the explicit main (is_entry with lower entry_priority) over

        // the implicit main, otherwise keep the last one (most complete).

        let mut func_positions: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();

        for (idx, func) in functions.iter().enumerate() {
            if let Some(ref name) = func.name {
                if let Some(&prev_idx) = func_positions.get(name) {
                    let prev = &functions[prev_idx];

                    let replace = match (prev.is_entry, func.is_entry) {
                        (false, true) => true,

                        (true, false) => false,

                        (true, true) => func.entry_priority < prev.entry_priority,

                        (false, false) => true,
                    };

                    if replace {
                        func_positions.insert(name.clone(), idx);
                    }
                } else {
                    func_positions.insert(name.clone(), idx);
                }
            }
        }

        let keep_set: std::collections::HashSet<usize> = func_positions.values().copied().collect();

        for (idx, func) in functions.iter().enumerate() {
            if !keep_set.contains(&idx) {
                continue; // Skip older duplicate
            }

            self.reset_function_locals();
            let return_type = self.get_function_return_type(func);

            self.set_current_function_return_type(return_type);

            self.generate_function_ir(func);
        }

        // Add main wrapper function that calls the Arabic main function

        self.add_main_wrapper(functions);

        // Emit global string constants AFTER functions since they're populated during generate_function_ir

        for (name, value) in &self.global_strings {
            let len = value.len() + 1;

            // Escape bytes as hex for LLVM IR compatibility

            let escaped: String = value
                .as_bytes()
                .iter()
                .map(|b| format!("\\{:02x}", b))
                .collect();

            self.ir_lines.push(format!(
                "{} = private constant [{} x i8] c\"{}\\00\"",
                name, len, escaped
            ));
        }

        if !self.global_strings.is_empty() {
            self.ir_lines.push(String::new());
        }

        // Runtime ABI verification

        if let Some(registry) = self.runtime_abi_registry.as_ref() {
            let verifier = RuntimeAbiVerifier::new(registry);

            let errors = verifier.verify_used_ir_declarations(&self.ir_lines);

            if !errors.is_empty() {
                eprintln!("Runtime ABI Verification Errors:");

                for error in &errors {
                    eprintln!("  - {}", error);
                }
            }
        }

        // F1: C-bound symbols must have one consistent declaration and no
        // definition in the same module.
        self.validate_c_extern_symbols();

        // Join all lines

        if let Some(err) = self.backend_error.take() {
            return Err(err);
        }
        Ok(self.ir_lines.join("\n"))
    }

    /// Clear per-function local maps before translating the next function.
    fn reset_function_locals(&mut self) {
        self.locals.clear();
        self.local_types.clear();
        self.local_shahin_types.clear();
        self.param_locals.clear();
    }

    /// F1: emit `declare` for each C-bound extern symbol registered in the
    /// SemanticArena, using its closed C ABI signature. Identical duplicates
    /// are deduplicated; a conflicting declaration/definition fails closed.
    fn add_c_extern_declarations(&mut self) {
        let mut decls: Vec<(
            String,
            Vec<crate::semantic::ShahinType>,
            crate::semantic::ShahinType,
        )> = Vec::new();
        for (sym, sig) in self.type_arena.iter_function_registry() {
            if let Some(cs) = self.type_arena.c_symbol_for(*sym) {
                let c_name = self.type_arena.pool().get(cs).to_string();
                let param_types: Vec<crate::semantic::ShahinType> = sig
                    .param_types
                    .iter()
                    .map(|tid| self.type_arena.type_id_to_shahin_type(*tid))
                    .collect();
                let ret_type = self.type_arena.type_id_to_shahin_type(sig.return_type);
                decls.push((c_name, param_types, ret_type));
            }
        }
        let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for (name, params, ret) in decls {
            let ret_ir = self.shahin_type_to_ir(&ret);
            let param_ir: Vec<String> = params.iter().map(|p| self.shahin_type_to_ir(p)).collect();
            let line = format!("declare {} @{}({})", ret_ir, name, param_ir.join(", "));
            if let Some(prev) = seen.get(&name) {
                if prev != &line {
                    self.backend_error = Some(format!(
                        "تعارض في توقيع رمز C الخارجي '{name}': '{prev}' مقابل '{line}'"
                    ));
                    return;
                }
                continue;
            }
            // Check declarations already emitted by the standard/runtime sections.
            for existing in &self.ir_lines {
                let trimmed = existing.trim();
                let Some(rest) = trimmed
                    .strip_prefix("declare ")
                    .or_else(|| trimmed.strip_prefix("define "))
                else {
                    continue;
                };
                let Some(at) = rest.find('@') else {
                    continue;
                };
                let after = &rest[at + 1..];
                let Some(open) = after.find('(') else {
                    continue;
                };
                if &after[..open] != name {
                    continue;
                }
                if trimmed.starts_with("define ") {
                    self.backend_error = Some(format!(
                        "تعارض: رمز C الخارجي '{name}' معرف أيضاً داخل الوحدة"
                    ));
                    return;
                }
                if trimmed != line {
                    self.backend_error = Some(format!(
                        "تعارض في إعلان رمز C الخارجي '{name}': '{trimmed}' مقابل '{line}'"
                    ));
                    return;
                }
            }
            seen.insert(name, line.clone());
            if !self.ir_lines.iter().any(|l| l.trim() == line) {
                self.ir_lines.push(line);
            }
        }
    }

    /// F1 (1.2): final fail-closed check that every C-bound symbol has one
    /// consistent `declare` and no competing `define` in the module.
    fn validate_c_extern_symbols(&mut self) {
        let mut c_names: Vec<String> = Vec::new();
        for (sym, _sig) in self.type_arena.iter_function_registry() {
            if let Some(cs) = self.type_arena.c_symbol_for(*sym) {
                let name = self.type_arena.pool().get(cs).to_string();
                if !c_names.contains(&name) {
                    c_names.push(name);
                }
            }
        }
        for name in c_names {
            let mut decl_line: Option<String> = None;
            let mut def_seen = false;
            for line in &self.ir_lines {
                let trimmed = line.trim();
                let Some(rest) = trimmed
                    .strip_prefix("declare ")
                    .or_else(|| trimmed.strip_prefix("define "))
                else {
                    continue;
                };
                let Some(at) = rest.find('@') else {
                    continue;
                };
                let after = &rest[at + 1..];
                let Some(open) = after.find('(') else {
                    continue;
                };
                if &after[..open] != name {
                    continue;
                }
                if trimmed.starts_with("define ") {
                    def_seen = true;
                    break;
                }
                if let Some(prev) = &decl_line {
                    if prev != trimmed {
                        self.backend_error = Some(format!(
                            "تعارض في إعلانات رمز C الخارجي '{name}': '{prev}' مقابل '{trimmed}'"
                        ));
                        return;
                    }
                } else {
                    decl_line = Some(trimmed.to_string());
                }
            }
            if def_seen {
                self.backend_error = Some(format!(
                    "تعارض: رمز C الخارجي '{name}' معرف أيضاً داخل الوحدة"
                ));
                return;
            }
            if decl_line.is_none() {
                self.backend_error =
                    Some(format!("رمز C الخارجي '{name}' مستخدم دون إعلان declare"));
                return;
            }
        }
    }

    /// Add standard library function declarations

    fn add_std_functions(&mut self) {
        // Print functions

        self.ir_lines
            .push("declare void @print_i64(i64)".to_string());

        self.ir_lines
            .push("declare void @print_double(double)".to_string());

        self.ir_lines
            .push("declare void @print_str(i8*)".to_string());

        // Note: Arabic print function اطبع_عدد is implemented in add_stdlib_implementations()

        // Input functions

        self.ir_lines.push("declare i64 @read_i64()".to_string());

        self.ir_lines
            .push("declare double @read_double()".to_string());

        self.ir_lines.push("declare i8* @read_str()".to_string());

        // Exit

        self.ir_lines.push("declare void @exit(i32)".to_string());

        // AO-POST-AUDIT-02 O-2: deterministic trap for an invalid dynamic shift
        // amount (outside [0, 63]); LLVM must never see an out-of-range shift.

        self.ir_lines.push("declare void @llvm.trap()".to_string());

        // Memory management

        self.ir_lines
            .push("declare i8* @shahin_malloc(i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_free(i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_copy_memory(i8*, i8*, i64)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_strdup(i8*)".to_string());

        // File I/O

        self.ir_lines
            .push("declare i64 @shahin_file_write(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_file_read(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_file_exists(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_file_exists_path(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_dir_exists(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_dir_exists_c(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_file_delete_c(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_dir_create_c(i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_current_dir()".to_string());

        self.ir_lines
            .push("declare i64 @shahin_file_write_all_bytes(i8*, i8*, i64)".to_string());

        // Character functions

        self.ir_lines
            .push("declare i64 @shahin_char_at(i8*, i64)".to_string());

        // Array functions

        self.ir_lines
            .push("declare i8* @shahin_array_new(i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_free(i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_free_with_drop(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_grow(i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_push_move(i8*, i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_replace_move(i8*, i64, i8*, i64, i8*)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_take(i8*, i64, i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_remove_drop(i8*, i64, i64, i8*)".to_string());
        self.ir_lines
            .push("declare void @shahin_array_remove_at(i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_insert_at(i8*, i64, i64)".to_string());
        self.ir_lines
            .push("declare void @shahin_array_reverse(i8*)".to_string());
        self.ir_lines
            .push("declare void @shahin_array_rotate_left(i8*)".to_string());
        self.ir_lines
            .push("declare void @shahin_array_sort(i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_index_of(i8*, i64)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_element_ptr(i8*, i64)".to_string());

        // D-8 M2: a borrow of an element needs the address of the slot, and a
        // missing element is a defined failure (not NULL).
        self.ir_lines
            .push("declare i8* @shahin_array_element_ref(i8*, i64)".to_string());

        // P0-b element lvalue primitives: the slot handle (box / nested array
        // descriptor) and the on-demand zeroed box for an aggregate element.
        self.ir_lines
            .push("declare i8* @shahin_array_element_handle(i8*, i64)".to_string());
        self.ir_lines
            .push("declare i8* @shahin_array_element_box(i8*, i64, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_dict_free(i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_get(i8*, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_set(i8*, i64, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_set_owned(i8*, i64, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array_length(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array_element_size(i8*)".to_string());

        // Typed allocation / raw element copy: used by the deep-clone loop for
        // an array read out of an aggregate (b.2 ABI in runtime.c).
        self.ir_lines
            .push("declare i8* @shahin_array_new_typed(i64, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_copy_in(i8*, i64, i8*, i64)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_push(i8*, i64)".to_string());

        // 2D Array functions

        self.ir_lines
            .push("declare i8* @shahin_array2d_new(i64, i64)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_get(i8*, i64, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array2d_set(i8*, i64, i64, i64)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_rows(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_cols(i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_array2d_free(i8*)".to_string());

        // Runtime bounds checking

        self.ir_lines
            .push("declare void @shahin_bounds_check(i64, i64, i8*)".to_string());

        // Dictionary functions

        self.ir_lines
            .push("declare i8* @shahin_dict_new()".to_string());

        self.ir_lines
            .push("declare i8* @shahin_dict_new_owned(i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_dict_add(i8*, i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_dict_add_owned(i8*, i8*, i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_dict_get(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i1 @shahin_dict_contains(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_dict_delete(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_dict_count(i8*)".to_string());

        // String functions

        self.ir_lines
            .push("declare i64 @shahin_strlen(i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_string_substring(i8*, i64, i64)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_string_concat(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_string_empty(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_string_find(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_string_replace(i8*, i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_string_to_number(i8*)".to_string());

        // B31 boolean predicates use the C int64_t (0/1) ABI. The call result
        // is normalized to the language's i1 boolean at the call site.
        self.ir_lines
            .push("declare i64 @shahin_str_starts_with(i8*, i8*)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_str_ends_with(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_number_to_string(i64)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_bool_to_string(i64)".to_string());

        // Time

        self.ir_lines
            .push("declare i64 @shahin_get_time()".to_string());

        self.ir_lines
            .push("declare i64 @shahin_get_time_ms()".to_string());

        self.ir_lines
            .push("declare void @shahin_time_sleep(i64)".to_string());

        // Math

        self.ir_lines
            .push("declare double @shahin_math_sin(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_cos(double)".to_string());
        self.ir_lines
            .push("declare double @shahin_math_acos(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_tan(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_sqrt(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_abs(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_pow(double, double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_round(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_floor(double)".to_string());

        self.ir_lines
            .push("declare double @shahin_math_ceil(double)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_math_is_integer(double)".to_string());

        // Random

        self.ir_lines
            .push("declare void @shahin_random_seed(i64)".to_string());

        self.ir_lines
            .push("declare double @shahin_random_float()".to_string());

        self.ir_lines
            .push("declare i64 @shahin_random_int(i64, i64)".to_string());

        // Character/string runtime

        self.ir_lines
            .push("declare i8* @shahin_char_to_string(i64)".to_string());

        self.ir_lines
            .push("declare i1 @shahin_str_compare(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_str_merge(i8*, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_str_copy(i8*)".to_string());

        self.ir_lines
            .push("declare void @shahin_show_error(i8*)".to_string());

        self.ir_lines
            .push("declare double @shahin_string_to_double(i8*)".to_string());

        // Self-host: extract text value of the current token from a token stream

        self.ir_lines.push(
            "declare i8* @w_x642x64ax645x647_x646x635_x627x644x645x641x631x62fx647(i64)"
                .to_string(),
        );

        self.ir_lines.push(String::new());
    }

    /// Declare the B31 stdlib runtime entry points lazily, only when called.
    ///
    /// These functions already have C implementations and semantic/lowering
    /// rows. Omitting their LLVM declarations made otherwise valid stdlib calls
    /// fail before llc. Predicate entries use the registered C i64 ABI; the
    /// call emitter normalizes their 0/1 result to Shahin's i1 boolean.
    fn add_b31_runtime_declarations(&mut self, functions: &[MirFunction]) {
        const DECLARATIONS: &[(&str, &str)] = &[
            (
                "shahin_time_to_text",
                "declare i8* @shahin_time_to_text(i64)",
            ),
            (
                "shahin_time_to_iso8601",
                "declare i8* @shahin_time_to_iso8601(i64)",
            ),
            ("shahin_time_year", "declare i64 @shahin_time_year(i64)"),
            ("shahin_time_month", "declare i64 @shahin_time_month(i64)"),
            ("shahin_time_day", "declare i64 @shahin_time_day(i64)"),
            ("shahin_time_hour", "declare i64 @shahin_time_hour(i64)"),
            ("shahin_time_minute", "declare i64 @shahin_time_minute(i64)"),
            ("shahin_time_second", "declare i64 @shahin_time_second(i64)"),
            (
                "shahin_time_mark_start",
                "declare i64 @shahin_time_mark_start()",
            ),
            (
                "shahin_time_mark_end",
                "declare i64 @shahin_time_mark_end()",
            ),
            (
                "shahin_str_find_from",
                "declare i64 @shahin_str_find_from(i8*, i8*, i64)",
            ),
            (
                "shahin_str_replace_all",
                "declare i8* @shahin_str_replace_all(i8*, i8*, i8*)",
            ),
            (
                "shahin_str_repeat",
                "declare i8* @shahin_str_repeat(i8*, i64)",
            ),
            (
                "shahin_str_split",
                "declare i8* @shahin_str_split(i8*, i8*)",
            ),
            (
                "shahin_str_split_numbers",
                "declare i8* @shahin_str_split_numbers(i8*, i8*)",
            ),
            (
                "shahin_double_to_text",
                "declare i8* @shahin_double_to_text(double)",
            ),
            ("shahin_str_upper", "declare i8* @shahin_str_upper(i8*)"),
            ("shahin_str_lower", "declare i8* @shahin_str_lower(i8*)"),
            (
                "shahin_str_swap_case",
                "declare i8* @shahin_str_swap_case(i8*)",
            ),
            (
                "shahin_str_trim_left",
                "declare i8* @shahin_str_trim_left(i8*)",
            ),
            (
                "shahin_str_trim_right",
                "declare i8* @shahin_str_trim_right(i8*)",
            ),
            ("shahin_str_trim", "declare i8* @shahin_str_trim(i8*)"),
            ("shahin_math_log", "declare double @shahin_math_log(double)"),
            (
                "shahin_math_log_base",
                "declare double @shahin_math_log_base(double, i64)",
            ),
            (
                "shahin_math_log10",
                "declare double @shahin_math_log10(double)",
            ),
            (
                "shahin_math_pow_int",
                "declare double @shahin_math_pow_int(double, i64)",
            ),
            (
                "shahin_math_square",
                "declare double @shahin_math_square(double)",
            ),
            (
                "shahin_math_cube",
                "declare double @shahin_math_cube(double)",
            ),
            (
                "shahin_math_trunc",
                "declare i64 @shahin_math_trunc(double)",
            ),
            (
                "shahin_i64_to_double",
                "declare double @shahin_i64_to_double(i64)",
            ),
            ("shahin_math_pi", "declare double @shahin_math_pi()"),
            ("shahin_math_e", "declare double @shahin_math_e()"),
            (
                "shahin_i64_to_double_precise",
                "declare double @shahin_i64_to_double_precise(i64)",
            ),
            ("shahin_random_char", "declare i64 @shahin_random_char()"),
            (
                "shahin_ptr_from_number",
                "declare i8* @shahin_ptr_from_number(i64)",
            ),
            (
                "shahin_ptr_to_number",
                "declare i64 @shahin_ptr_to_number(i8*)",
            ),
            ("shahin_ptr_read", "declare i64 @shahin_ptr_read(i8*)"),
            (
                "shahin_ptr_write",
                "declare void @shahin_ptr_write(i8*, i64)",
            ),
            // P2/S2: UTF-8 glob pattern matching
            (
                "shahin_str_match",
                "declare i64 @shahin_str_match(i8*, i8*)",
            ),
            // P2/S3: Full file I/O (generation-checked opaque handles)
            (
                "shahin_file_open",
                "declare i64 @shahin_file_open(i8*, i64)",
            ),
            (
                "shahin_file_open_mode",
                "declare i64 @shahin_file_open_mode(i8*, i8*)",
            ),
            ("shahin_file_close", "declare i64 @shahin_file_close(i64)"),
            (
                "shahin_file_read_line",
                "declare i8* @shahin_file_read_line(i64)",
            ),
            (
                "shahin_file_write_handle",
                "declare i64 @shahin_file_write_handle(i64, i8*, i64)",
            ),
            (
                "shahin_file_write_text",
                "declare i64 @shahin_file_write_text(i64, i8*)",
            ),
            (
                "shahin_file_read_all",
                "declare i8* @shahin_file_read_all(i8*)",
            ),
            (
                "shahin_file_write_all",
                "declare i8* @shahin_file_write_all(i8*, i8*)",
            ),
            ("shahin_file_delete", "declare i8* @shahin_file_delete(i8*)"),
            ("shahin_dir_create", "declare i8* @shahin_dir_create(i8*)"),
            ("shahin_file_size", "declare i64 @shahin_file_size(i8*)"),
            // P2/S3: OS info, CLI args, and UTF-8 environment variables
            ("shahin_os_name", "declare i8* @shahin_os_name()"),
            ("shahin_argc", "declare i64 @shahin_argc()"),
            ("shahin_argv", "declare i8* @shahin_argv(i64)"),
            ("shahin_env_get", "declare i8* @shahin_env_get(i8*)"),
            ("shahin_env_set", "declare i64 @shahin_env_set(i8*, i8*)"),
            ("shahin_env_remove", "declare i64 @shahin_env_remove(i8*)"),
            // P2/S4: Compact UTF-8 JSON runtime
            ("shahin_json_parse", "declare i8* @shahin_json_parse(i8*)"),
            (
                "shahin_json_stringify",
                "declare i8* @shahin_json_stringify(i8*)",
            ),
            ("shahin_json_number", "declare i8* @shahin_json_number(i64)"),
            (
                "shahin_json_double",
                "declare i8* @shahin_json_double(double)",
            ),
            ("shahin_json_bool", "declare i8* @shahin_json_bool(i64)"),
            ("shahin_json_null", "declare i8* @shahin_json_null()"),
            ("shahin_json_string", "declare i8* @shahin_json_string(i8*)"),
            (
                "shahin_json_array_new",
                "declare i8* @shahin_json_array_new()",
            ),
            (
                "shahin_json_array_push",
                "declare void @shahin_json_array_push(i8*, i8*)",
            ),
            (
                "shahin_json_array_len",
                "declare i64 @shahin_json_array_len(i8*)",
            ),
            (
                "shahin_json_array_get",
                "declare i8* @shahin_json_array_get(i8*, i64)",
            ),
            (
                "shahin_json_object_new",
                "declare i8* @shahin_json_object_new()",
            ),
            (
                "shahin_json_object_set",
                "declare void @shahin_json_object_set(i8*, i8*, i8*)",
            ),
            (
                "shahin_json_object_get",
                "declare i8* @shahin_json_object_get(i8*, i8*)",
            ),
            (
                "shahin_json_object_has",
                "declare i64 @shahin_json_object_has(i8*, i8*)",
            ),
            (
                "shahin_json_get_type",
                "declare i64 @shahin_json_get_type(i8*)",
            ),
            (
                "shahin_json_get_number",
                "declare i64 @shahin_json_get_number(i8*)",
            ),
            (
                "shahin_json_is_integer",
                "declare i64 @shahin_json_is_integer(i8*)",
            ),
            (
                "shahin_json_get_string",
                "declare i8* @shahin_json_get_string(i8*)",
            ),
            ("shahin_json_free", "declare void @shahin_json_free(i8*)"),
            // P3/F2: Generation-checked TCP networking
            ("shahin_tcp_listen", "declare i64 @shahin_tcp_listen(i64)"),
            (
                "shahin_tcp_local_port",
                "declare i64 @shahin_tcp_local_port(i64)",
            ),
            ("shahin_tcp_accept", "declare i64 @shahin_tcp_accept(i64)"),
            (
                "shahin_tcp_connect",
                "declare i64 @shahin_tcp_connect(i8*, i64)",
            ),
            ("shahin_tcp_send", "declare i64 @shahin_tcp_send(i64, i8*)"),
            ("shahin_tcp_recv", "declare i8* @shahin_tcp_recv(i64, i64)"),
            ("shahin_tcp_close", "declare i64 @shahin_tcp_close(i64)"),
            // P3/F3: Safe synchronization primitives & thread metadata
            ("shahin_mutex_new", "declare i8* @shahin_mutex_new(i64)"),
            (
                "shahin_mutex_set",
                "declare void @shahin_mutex_set(i8*, i64)",
            ),
            ("shahin_mutex_get", "declare i64 @shahin_mutex_get(i8*)"),
            (
                "shahin_mutex_add",
                "declare i64 @shahin_mutex_add(i8*, i64)",
            ),
            ("shahin_mutex_free", "declare void @shahin_mutex_free(i8*)"),
            ("shahin_cpu_count", "declare i64 @shahin_cpu_count()"),
            ("shahin_thread_id", "declare i64 @shahin_thread_id()"),
            (
                "shahin_tcp_set_timeout",
                "declare i64 @shahin_tcp_set_timeout(i64, i64)",
            ),
            ("shahin_channel_new", "declare i8* @shahin_channel_new(i64)"),
            (
                "shahin_channel_send",
                "declare i64 @shahin_channel_send(i8*, i64)",
            ),
            (
                "shahin_channel_recv",
                "declare i64 @shahin_channel_recv(i8*)",
            ),
            ("shahin_channel_len", "declare i64 @shahin_channel_len(i8*)"),
            (
                "shahin_channel_close",
                "declare void @shahin_channel_close(i8*)",
            ),
            (
                "shahin_channel_free",
                "declare void @shahin_channel_free(i8*)",
            ),
            (
                "shahin_thread_contention_test",
                "declare i64 @shahin_thread_contention_test(i64, i64, i8*)",
            ),
            // P3/F2: Real OS threads (spawn takes a closure function pointer)
            (
                "shahin_thread_spawn",
                "declare i64 @shahin_thread_spawn(i8*, i64)",
            ),
            ("shahin_thread_join", "declare i64 @shahin_thread_join(i64)"),
            // P3/F3: ownership-guarded mutable cell (all i64 tokens/values)
            (
                "shahin_owned_cell_new",
                "declare i64 @shahin_owned_cell_new(i64)",
            ),
            (
                "shahin_owned_cell_lock",
                "declare i64 @shahin_owned_cell_lock(i64)",
            ),
            (
                "shahin_owned_cell_try_lock",
                "declare i64 @shahin_owned_cell_try_lock(i64)",
            ),
            (
                "shahin_owned_cell_read",
                "declare i64 @shahin_owned_cell_read(i64)",
            ),
            (
                "shahin_owned_cell_write",
                "declare i64 @shahin_owned_cell_write(i64, i64)",
            ),
            (
                "shahin_owned_cell_add",
                "declare i64 @shahin_owned_cell_add(i64, i64)",
            ),
            (
                "shahin_owned_cell_unlock",
                "declare i64 @shahin_owned_cell_unlock(i64)",
            ),
            (
                "shahin_owned_cell_release",
                "declare i64 @shahin_owned_cell_release(i64)",
            ),
            (
                "shahin_owned_cell_valid",
                "declare i64 @shahin_owned_cell_valid(i64)",
            ),
        ];

        for (symbol, declaration) in DECLARATIONS {
            if module_calls_symbol(functions, symbol) {
                self.ir_lines.push(declaration.to_string());
            }
        }
    }

    /// Declare the memory-API runtime entry points only when the module calls
    /// them. The declarations are emitted lazily so the ABI surface of a module
    /// stays limited to the symbols it actually references (and so the golden
    /// IR of programs that do not use the memory API is unchanged).
    fn add_memory_api_declarations(&mut self, functions: &[MirFunction]) {
        const DECLARATIONS: [(&str, &str); 4] = [
            ("shahin_realloc", "declare i8* @shahin_realloc(i8*, i64)"),
            (
                "shahin_memory_copy",
                "declare void @shahin_memory_copy(i8*, i8*, i64)",
            ),
            (
                "shahin_zero_memory",
                "declare void @shahin_zero_memory(i8*, i64)",
            ),
            (
                "shahin_memory_equal",
                "declare i1 @shahin_memory_equal(i8*, i8*, i64)",
            ),
        ];

        for (symbol, declaration) in DECLARATIONS {
            if module_calls_symbol(functions, symbol) {
                self.ir_lines.push(declaration.to_string());
            }
        }
    }

    /// Add implementations for Arabic stdlib functions

    fn add_stdlib_implementations(&mut self) {
        // اطبع_عدد - wrapper around print_i64

        self.ir_lines
            .push("; Arabic stdlib function implementations".to_string());

        self.ir_lines
            .push("define void @w_x627x637x628x639_x639x62fx62f(i64 %value) {".to_string());

        self.ir_lines.push("entry:".to_string());

        self.ir_lines
            .push("  call void @print_i64(i64 %value)".to_string());

        self.ir_lines.push("  ret void".to_string());

        self.ir_lines.push("}".to_string());

        self.ir_lines.push(String::new());
    }

    /// Add struct type definitions

    /// Note: We're using inline struct types in alloca, so we don't need named type definitions

    /// This function is kept for potential future use with named types

    fn add_struct_definitions(&mut self) {

        // We're using inline struct types (e.g., { i32, i32 }) instead of named types

        // So we don't generate named type definitions here to avoid issues with non-ASCII names

        // If named types are needed in the future, we would sanitize the names here
    }

    /// Add main wrapper function that calls the Arabic main function

    fn add_main_wrapper(&mut self, functions: &[MirFunction]) {
        // Find the main function to call using is_entry flag and entry_priority

        // Priority: 1) Functions with is_entry=true (lowest entry_priority first) 2) Fallback to string matching

        let mut target_func_name: Option<String> = None;

        // First, try to find function with is_entry flag (highest priority first)

        let mut entry_functions: Vec<&MirFunction> =
            functions.iter().filter(|f| f.is_entry).collect();

        entry_functions.sort_by_key(|f| f.entry_priority);

        if let Some(func) = entry_functions.first() {
            if let Some(ref name) = func.name {
                target_func_name = Some(name.clone());
            }
        }

        // Second, if no is_entry function, try to find main function by exact name

        if target_func_name.is_none() {
            let main_names = ["shahin_main", "main"];

            for func in functions {
                if let Some(ref name) = func.name {
                    for main_name in &main_names {
                        if name == *main_name {
                            target_func_name = Some(name.clone());

                            break;
                        }
                    }

                    if target_func_name.is_some() {
                        break;
                    }
                }
            }
        }

        // Third, try to find Arabic main by checking if the function name contains specific hex patterns

        if target_func_name.is_none() {
            for func in functions {
                if let Some(ref name) = func.name {
                    // Check for Arabic main patterns

                    if name.contains("x627") && name.contains("x644") && name.contains("x631") {
                        target_func_name = Some(name.clone());

                        break;
                    }

                    // Also try the اله variant (الرئيسيه)

                    if name.contains("x627") && name.contains("x644") && name.contains("x62a") {
                        target_func_name = Some(name.clone());

                        break;
                    }
                }
            }
        }

        // Fourth, try to find a function with no parameters and NOT a struct method

        if target_func_name.is_none() {
            for func in functions {
                if let Some(ref name) = func.name {
                    // Skip internal functions and test functions

                    if !name.starts_with("shahin_")
                        && !name.starts_with("__")
                        && !name.to_lowercase().contains("test")
                    {
                        // Skip struct methods - they have parameters (the receiver)

                        let parts: Vec<&str> = name.split('_').collect();

                        let is_struct_method = parts.len() >= 3
                            && parts.iter().skip(1).all(|p| {
                                p.starts_with('x')
                                    && p.chars().skip(1).all(|c| c.is_ascii_hexdigit())
                            });

                        if !is_struct_method && func.param_count == 0 {
                            target_func_name = Some(name.clone());

                            break;
                        }
                    }
                }
            }
        }

        // Fifth, if still no target, just pick any non-internal, non-struct-method function

        if target_func_name.is_none() {
            for func in functions {
                if let Some(ref name) = func.name {
                    if !name.starts_with("shahin_") && !name.starts_with("__") {
                        let parts: Vec<&str> = name.split('_').collect();

                        let is_struct_method = parts.len() >= 3
                            && parts.iter().skip(1).all(|p| {
                                p.starts_with('x')
                                    && p.chars().skip(1).all(|c| c.is_ascii_hexdigit())
                            });

                        if !is_struct_method {
                            target_func_name = Some(name.clone());

                            break;
                        }
                    }
                }
            }
        }

        // If no Arabic main found, use the first function in the list

        // that is NOT a struct method

        if target_func_name.is_none() {
            for func in functions {
                if let Some(ref name) = func.name {
                    // Skip internal functions

                    if !name.starts_with("shahin_") && !name.starts_with("__") {
                        // Detect struct methods by checking if the function name contains

                        // a pattern like "w_xHEX_xHEX" (struct_method format)

                        // Regular functions: w_xHEX (e.g., w_x627x62cx645x639 for اجمع)

                        // Struct methods: w_xHEX_xHEX (e.g., w_x646x642x637x629_x62cx645x639 for نقطة_جمع)

                        // The key difference is that struct methods have TWO hex parts separated by underscore

                        let parts: Vec<&str> = name.split('_').collect();

                        let is_struct_method = parts.len() >= 3
                            && parts.iter().skip(1).all(|p| {
                                p.starts_with('x')
                                    && p.chars().skip(1).all(|c| c.is_ascii_hexdigit())
                            });

                        if !is_struct_method {
                            // Always sanitize (consistent helper — ensures Arabic names get `w_` prefix)

                            target_func_name = Some(self.sanitize_name(name));

                            break;
                        }
                    }
                }
            }
        }

        // Second pass: if still no target, just pick any non-internal function

        if target_func_name.is_none() {
            for func in functions {
                if let Some(ref name) = func.name {
                    if !name.starts_with("shahin_") && !name.starts_with("__") {
                        // Always sanitize

                        target_func_name = Some(self.sanitize_name(name));

                        break;
                    }
                }
            }
        }

        // Add the main wrapper

        self.ir_lines.push(String::new());

        self.ir_lines.push("; Main wrapper function".to_string());

        // Main wrapper returns i32 but calls function that returns i64

        self.ir_lines.push("define i32 @main() {".to_string());

        self.ir_lines.push("entry:".to_string());

        // AO-E2E-ENTRY-01: the resolution ladder above records the raw MIR name in six
        // of its eight paths and the sanitized name in two. The consumer is the IR
        // symbol authority: definition sites emit `sanitize_name(func.name)`, so the
        // name is normalized once here rather than at each producer. `sanitize_name`
        // is idempotent — a name already carrying the `w_`/`shahin_`/`print_`/`read_`
        // prefix passes through — so the two already-sanitized paths are unaffected.
        // Before this, an Arabic-named entry produced `call i32 @رئيسي()`, which `llc`
        // rejects outright ("expected value token"); and because the return-type lookup
        // below compares sanitized names, the raw target also missed every function,
        // leaving the i32 default in place and turning a `void` entry into a named
        // `%result` call — a second `llc` error behind the first.
        if let Some(target_raw_name) = target_func_name {
            let target_sanitized_name = self.sanitize_name(&target_raw_name);

            // Get the return type of the target function

            let mut call_return_type = "i32".to_string();

            let mut func_returns_struct = false;

            let mut target_param_count = 0usize;

            let mut target_display_name = target_raw_name.clone();

            for func in functions {
                if let Some(ref name) = func.name {
                    // Compare using sanitized names on both sides for consistency

                    if self.sanitize_name(name) == target_sanitized_name {
                        call_return_type = self.get_function_return_type(func);

                        func_returns_struct = func.returns_struct;

                        target_param_count = func.param_count;

                        // The ladder records the raw MIR name in six of its eight
                        // paths and the sanitized name in two (AO-E2E-ENTRY-01), so
                        // the resolved name is not a stable thing to print. The
                        // function's own name is.
                        target_display_name = name.clone();

                        break;
                    }
                }
            }

            // AO-MAIN-WRAPPER-ARITY-01: the wrapper
            // emitted `call @target()` — zero arguments — for EVERY resolution the
            // ladder produced. Stages 1–4 are safe (the declared entry is
            // parameterless, or stage 4 selects a `param_count == 0` function by
            // construction), but stages 5–7 pick "any non-internal function",
            // including one with parameters. The result was invalid IR:
            // `call i64 @w_بداية()` against `define i64 @w_بداية(i8* %param_0)`.
            // `llc` does not verify input modules, so the pipeline reported a
            // successful build, linked, and RAN the program with an argument
            // register holding whatever the ABI left there — undefined behaviour
            // sold as a clean compile (`compiler/lexer_state.sha`, `a1.sha`;
            // measured 2026-11-05).
            //
            // A program with no parameterless entry has no argument source: there
            // is nothing honest to pass. So the wrapper says so and does not call.
            // The file still compiles (these are library-shaped programs the corpus
            // and the self-host track must keep building), the exit code is
            // unchanged, and nothing arbitrary runs. The warning is on stderr with
            // a stable marker so a test can pin both the refusal and the reason.
            if target_param_count > 0 {
                eprintln!(
                    "[ENTRY-SYNTH] the resolved entry '{}' has {} parameter(s) and the program declares no parameterless entry function; the synthesized main does NOT call it — there is no argument source, and a zero-argument call would be invalid IR the backend silently accepts. Give the program a parameterless entry (دالة رئيسية) if it is meant to run.",
                    target_display_name, target_param_count
                );
                self.ir_lines.push("  ret i32 0".to_string());
                self.ir_lines.push("}".to_string());
                return;
            }

            // Call the target function and return its result

            // Convert i64 result to i32 for main wrapper

            // Handle struct returns via sret

            if call_return_type == "i64" {
                self.ir_lines.push(format!(
                    "  %result = call {} @{}()",
                    call_return_type, target_sanitized_name
                ));

                self.ir_lines
                    .push("  %result_i32 = trunc i64 %result to i32".to_string());

                self.ir_lines.push("  ret i32 %result_i32".to_string());
            } else if func_returns_struct {
                // Struct return type - use sret (hidden pointer) convention

                // The function is defined as void @func(type* sret(type) %sret_ptr)

                self.ir_lines
                    .push(format!("  %struct_ret = alloca {}", call_return_type));

                self.ir_lines.push(format!(
                    "  call void @{}({}* %struct_ret)",
                    target_sanitized_name, call_return_type
                ));

                self.ir_lines.push("  ret i32 0".to_string());
            } else if call_return_type == "void" {
                // M1-ABI-AUTHORITY / A.4: a void entry function yields no value.
                // The call must not be given a name (`%result = call void @f`
                // is rejected by llc as "instructions returning void cannot
                // have a name"), and the i32 wrapper returns 0.
                self.ir_lines
                    .push(format!("  call void @{}()", target_sanitized_name));

                self.ir_lines.push("  ret i32 0".to_string());
            } else {
                self.ir_lines.push(format!(
                    "  %result = call {} @{}()",
                    call_return_type, target_sanitized_name
                ));

                self.ir_lines.push(if call_return_type == "i32" {
                    format!("  ret {} %result", call_return_type)
                } else {
                    // F7 (`AO-CORPUS-TRIAGE-01`): the wrapper is `define i32 @main()`,
                    // but this fallback branch used to return the CALLEE's type --
                    // for a `نص`-returning entry that is `ret i8* %result`, which llc
                    // rejects ("value doesn't match function result type 'i32'"), so
                    // any such program failed to compile. A pointer/float is not a
                    // meaningful exit code: keep the call (its result is unused and
                    // naming it is legal) and report success.
                    "  ret i32 0".to_string()
                });
            }
        } else {
            // No function found - just return 0

            self.ir_lines.push("  ret i32 0".to_string());
        }

        self.ir_lines.push("}".to_string());
    }

    /// Convert ShahinType to IR type string

    fn shahin_type_to_ir(&self, ty: &ShahinType) -> String {
        // TypeVar Flow Audit: LLVM IR Generation

        use crate::typevar_audit;

        let llvm_audit =
            typevar_audit::TypeVarAuditResult::new("LLVM IR Generation".to_string(), ty);

        llvm_audit.log();

        // Validate INV-MD40
        typevar_audit::validate_inv_md40("LLVM IR Generation", llvm_audit.typevar_count);

        if ty.is_builtin_collection() {
            return "i8*".to_string();
        }

        // BLK-1: Single source of truth — canonical Optional / Result
        // representation from semantic_arena.rs. Applies to:
        //   ShahinType::Optional(T)        -> { T_ir, i1 }
        //   ShahinType::Generic("result")  -> { { ok_ir, err_ir }, i1 }
        // User-defined enums and other generics fall through to the legacy
        // paths below (explicitly OUT OF SCOPE per BLK-1 contract).
        if let Some(canon) = self.type_arena.canonical_opt_res_by_shahin_type(ty) {
            return canon.build_llvm_struct_type(|st| self.shahin_type_to_ir(st));
        }

        match ty {
            ShahinType::Void => "void".to_string(),

            ShahinType::Boolean => "i1".to_string(),

            ShahinType::Char => "i64".to_string(), // Unicode scalar value (consistent with runtime.c)

            ShahinType::Byte => "i8".to_string(), // 8-bit unsigned integer

            ShahinType::Number | ShahinType::Int64 => "i64".to_string(),

            ShahinType::Int32 => "i32".to_string(),

            ShahinType::Float | ShahinType::Float64 | ShahinType::Float32 => "double".to_string(),

            ShahinType::Str => "i8*".to_string(),

            ShahinType::TypeVar(id) => {
                // P0: TypeVar Resolution - This is a critical architectural bug

                // TypeVars should be resolved during monomorphization before MIR generation

                // If we reach here, it means the type information was lost in the pipeline

                eprintln!(

                    "ERROR: unresolved TypeVar({}) in IR generation - this indicates a monomorphization failure",

                    id

                );

                eprintln!("This violates the TypeVar Resolution invariant (INV-MD40)");

                eprintln!(
                    "Type information was lost between Semantic Analysis and LLVM IR generation"
                );

                // As a temporary fallback, use i64 to avoid crashing

                // TODO: Remove this fallback once monomorphization is fixed

                "i64".to_string()
            }

            ShahinType::Struct(_name, fields) => {
                // Generate inline struct type definition

                let field_types: Vec<String> = fields
                    .iter()
                    .map(|(_field_name, field_type)| self.shahin_type_to_ir(field_type))
                    .collect();

                format!("{{ {} }}", field_types.join(", "))
            }

            ShahinType::Enum(_name, _variants) => {
                // For simple enum representation, use { i64, i64 } where:

                // - first i64 is the tag (variant index)

                // - second i64 is the data (or 0 for unit variants)

                "{ i64, i64 }".to_string()
            }

            ShahinType::Generic(name, params) => {
                // A built-in Option/Result instance is a tagged aggregate, not
                // an opaque named type: `{ i64 tag, T0, T1, ... }`. Rendering it
                // inline keeps the definition, the constructors, the match arms
                // and the call sites on one layout, and avoids emitting a
                // reference to a type that is never defined.

                if let Some(ir) = self.builtin_enum_instance_ir_type(name, params) {
                    return ir;
                }

                // For other generics, create a unique name based on type parameters.

                // The name must stay a plain (possibly non-ASCII) identifier: the

                // leading '%' is reserved for local value names, and an unquoted

                // '%<name>' in a define/call position is rejected by llc as

                // "expected type". Quote the full tagged name so any byte-legal

                // character in a type name is valid LLVM IR.

                let param_types: Vec<String> =
                    params.iter().map(|p| self.shahin_type_to_ir(p)).collect();

                format!("\"{}_{}\"", name, param_types.join("_"))
            }

            ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
                // Function type: params -> return

                let param_types: Vec<String> =
                    params.iter().map(|p| self.shahin_type_to_ir(p)).collect();

                let ret_ir = self.shahin_type_to_ir(ret);

                format!("{} ({})*", ret_ir, param_types.join(", "))
            }

            ShahinType::Future(t) => {
                // Future is represented as pointer for now

                let inner_ir = self.shahin_type_to_ir(t);

                format!("{}*", inner_ir)
            }

            ShahinType::Send | ShahinType::Sync => {
                // Thread safety markers - represented as i1 for now

                "i1".to_string()
            }

            ShahinType::Region(t) => {
                // Region-based memory - treat as pointer

                let inner_ir = self.shahin_type_to_ir(t);

                format!("{}*", inner_ir)
            }

            ShahinType::EnumVariant(_, _) => {
                // Enum variant - treat as i64

                "i64".to_string()
            }

            ShahinType::Array(_inner, _) => {
                // Arrays are represented as i8* to match C runtime void*

                "i8*".to_string()
            }

            ShahinType::Pointer(inner) => match inner.as_ref() {
                // A bare `مؤشر` has no pointee information; LLVM rejects
                // `void*`. The runtime ABI (including `shahin_malloc`) uses
                // opaque `i8*`, so an opaque Shahin pointer lowers to it.
                ShahinType::Void | ShahinType::Unknown => "i8*".to_string(),
                _ => {
                    let inner_ir = self.shahin_type_to_ir(inner);

                    format!("{}*", inner_ir)
                }
            },

            ShahinType::Ref(inner, _) => {
                let inner_ir = self.shahin_type_to_ir(inner);

                format!("{}*", inner_ir)
            }

            ShahinType::Optional(_inner) => {
                // BLK-1: This arm is now unreachable for canonical Optional
                // builtins — handled above by the semantic_arena.rs SSoT
                // short-circuit. Preserved here as a defensive fallback only
                // for user-code that constructs ShahinType::Optional directly
                // OUTSIDE the registered-type-id pipeline (rare). Uses the
                // same canonical layout (data=field0, tag=field1, tag=i1).
                let inner_ir = self.shahin_type_to_ir(_inner);
                format!("{{ {}, i1 }}", inner_ir)
            }

            ShahinType::TraitObject(_) => {
                // Trait object is 2 pointers: data_ptr + vtable_ptr

                "{ i8*, i8* }".to_string()
            }

            ShahinType::Unknown => "i32".to_string(),
        }
    }

    // ══════════════════════════════════════════════════════════════════
    // AO-STRUCT-LAYOUT-01 — the single struct layout authority
    // ══════════════════════════════════════════════════════════════════
    //
    // DEBT-E2E-01 (`docs/compiler/AO-E2E-SWEEP-01.md`). Before this section,
    // three helpers (`get_struct_field_offset`, `get_struct_ir_type`,
    // `get_struct_field_type`) each walked their own name-keyed ladder and each
    // ended in a **silent default** — slot `0`, `{ i32 }`, `i32`. Measured on
    // `هيكل نقطة { س: عدد, ص: عدد }` with `اطبع(ن.س)`:
    //
    //   * the arena interns the struct as `نقطه` (as written in the source)
    //     while every ladder asked only for the ه→ة-normalized `نقطة`, so the
    //     name lookups missed even though the type was registered;
    //   * `Rvalue::StructConstruct` discarded its own `result_ty`, which *did*
    //     carry the authoritative `TypeId(14)`;
    //   * the defaults then emitted the same GEP for both fields —
    //     `%3 = getelementptr { i32 }, { i32 }* %1, i32 0, i32 0` twice — and the
    //     program printed **20** for field `س`, with exit status 0 and no
    //     diagnostic. Mis-addressed memory, reported as success.
    //
    // A lowering site now asks `resolve_aggregate_ir_type` for the aggregate and
    // `resolve_field_shape` for the slot; both walk one ladder
    // (`user_struct_layout`), and at the end of that ladder is `Err`, not a
    // guess. The failing default is gone from the file, so it cannot be
    // reintroduced by a new caller.
    //
    // Resolution order, authoritative first:
    //   1. the MIR rvalue's own `TypeId` — the value the front end just produced,
    //      independent of how its name was spelled downstream;
    //   2. the generic instantiation table, keyed by name;
    //   3. the arena's named types, keyed by name — **both** spellings.

    /// Field list of a `TypeId` that names a non-empty struct, in declaration
    /// order.
    ///
    /// A `Struct` kind with an empty field list is a *placeholder*, not a
    /// layout: `SemanticArena::shahin_type_to_arena_kind` interns
    /// `ArenaTypeKind::Struct(sym, vec![])` for any bare struct name it meets.
    /// Accepting one would fabricate the aggregate `{ }`.
    fn struct_fields_of_type_id(&self, type_id: TypeId) -> Option<Vec<(String, ShahinType)>> {
        // A reference/pointer to a struct carries the same field layout as
        // the pointee: dereference one level so the TypeId authority can
        // answer for `&T`/`*T` operands without a name-based fallback.
        if let Some(ArenaTypeKind::Ref(inner, _) | ArenaTypeKind::Pointer(inner)) =
            self.type_arena.lookup_type_by_id(type_id)
        {
            return self.struct_fields_of_type_id(*inner);
        }
        let ArenaTypeKind::Struct(_, fields) = self.type_arena.lookup_type_by_id(type_id)? else {
            return None;
        };
        if fields.is_empty() {
            return None;
        }
        Some(
            fields
                .iter()
                .map(|(fsym, ftid)| {
                    (
                        self.type_arena.pool().get(*fsym).to_string(),
                        self.type_arena.type_id_to_shahin_type(*ftid),
                    )
                })
                .collect(),
        )
    }

    /// Arabic name equality tolerant of the ة/ه spelling drift between the
    /// analyzer's interned names and the strings MIR lowers carry.
    fn arabic_name_eq(a: &str, b: &str) -> bool {
        if a == b {
            return true;
        }
        let ta = a.replace('\u{0647}', "\u{0629}");
        let tb = b.replace('\u{0647}', "\u{0629}");
        if ta == tb {
            return true;
        }
        crate::trait_checker::normalize_arabic_name(a)
            == crate::trait_checker::normalize_arabic_name(b)
    }

    /// The one place this backend decides a user struct's field layout.
    ///
    /// `None` means the layout is not knowable here, and every caller turns that
    /// into a hard codegen error. Returning a default field list would be the
    /// DEBT-E2E-01 bug wearing a new hat.
    ///
    /// `declared_fields` is what the lowering site itself knows about the value
    /// being addressed (for example the type primed for the object's local) and
    /// is consulted only after both authoritative lookups come up empty.
    fn user_struct_layout(
        &self,
        struct_type: &str,
        value_type_id: Option<TypeId>,
        declared_fields: Option<Vec<(String, ShahinType)>>,
    ) -> Option<Vec<(String, ShahinType)>> {
        // 1. The rvalue's own TypeId.
        if let Some(tid) = value_type_id {
            if let Some(fields) = self.struct_fields_of_type_id(tid) {
                return Some(fields);
            }
            if let Some(ShahinType::Struct(_, fields)) = self.resolve_shahin_type(tid) {
                if !fields.is_empty() {
                    return Some(fields);
                }
            }
        }

        // No fallback: layout must come from TypeId authority.
        None
    }

    /// The field list of the struct an operand names, taken from the type this
    /// backend primed for that operand's local. `None` when the local's declared
    /// type is not a user struct.
    fn operand_local_struct_fields(&self, object: &Operand) -> Option<Vec<(String, ShahinType)>> {
        let local = match object {
            Operand::Copy(_, place) | Operand::Move(_, place) => place.local(),
            Operand::Constant(_, _) => return None,
        };
        match self.local_shahin_types.get(&local) {
            Some(ShahinType::Struct(_, fields)) if !fields.is_empty() => Some(fields.clone()),
            Some(ShahinType::Ref(inner, _) | ShahinType::Pointer(inner)) => match inner.as_ref() {
                ShahinType::Struct(_, fields) if !fields.is_empty() => Some(fields.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The aggregate IR type of a resolved layout: the same field list, in the
    /// same order, that the slot indices come from. A GEP's value type and its
    /// index used to be resolved twice, by two ladders, and disagreed.
    fn layout_ir_type(&self, fields: &[(String, ShahinType)]) -> String {
        let inner: Vec<String> = fields
            .iter()
            .map(|(_, ty)| self.shahin_type_to_ir(ty))
            .collect();
        format!("{{ {} }}", inner.join(", "))
    }

    /// True when `struct_type` denotes a tagged aggregate — a built-in
    /// Option/Result instance or a user enum — rather than a user struct.
    fn is_tagged_aggregate(&self, struct_type: &str) -> bool {
        let normalized = struct_type.replace('\u{0647}', "\u{0629}");
        if normalized == "enum" || normalized.starts_with("enum_") {
            return true;
        }
        for name in [struct_type, normalized.as_str()] {
            if let Some(tid) = self.type_arena.lookup_type_id_by_name(name) {
                if matches!(
                    self.type_arena.lookup_type_by_id(tid),
                    Some(ArenaTypeKind::Enum(_, _))
                ) {
                    return true;
                }
            }
        }
        false
    }

    /// What the backend says when no authority can answer for a layout. Names
    /// the type, the field, the TypeId it was given, and the field list it did
    /// find — never a stack frame, never a silent skip.
    fn unresolved_layout_diagnostic(
        &self,
        struct_type: &str,
        field: &str,
        value_type_id: Option<TypeId>,
    ) -> String {
        let known_fields = self
            .type_arena
            .lookup_type_id_by_name(struct_type)
            .and_then(|tid| self.struct_fields_of_type_id(tid))
            .map(|fields| {
                fields
                    .iter()
                    .map(|(n, _)| n.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "no registered layout".to_string());
        format!(
            "[SH-IR-LAYOUT] cannot resolve the layout of {} (field {:?}, value TypeId {:?}); \
             registered fields for that name: [{}]. The backend refuses to default a field to \
             slot 0 or an aggregate to {{ i32 }}: a guessed layout mis-addresses memory, prints \
             a wrong value and exits 0 (DEBT-E2E-01).",
            if struct_type.is_empty() {
                "<empty struct_type>"
            } else {
                struct_type
            },
            field,
            value_type_id.map(|t| t.0),
            known_fields,
        )
    }

    /// The LLVM aggregate type to address `struct_type` through.
    fn resolve_aggregate_ir_type(
        &self,
        struct_type: &str,
        value_type_id: Option<TypeId>,
        declared_fields: Option<Vec<(String, ShahinType)>>,
    ) -> Result<String, String> {
        // Built-in Option/Result: the canonical SSoT owns the layout (BLK-1).
        if let Some(canon) = self.resolve_canonical_by_struct_name(struct_type) {
            return Ok(canon.build_llvm_struct_type(|st| self.shahin_type_to_ir(st)));
        }
        // User struct: the single layout authority.
        if let Some(fields) = self.user_struct_layout(struct_type, value_type_id, declared_fields) {
            return Ok(self.layout_ir_type(&fields));
        }
        // User enum: its existing tag/payload view, unchanged.
        if self.is_tagged_aggregate(struct_type) {
            if let Some(ir) = self.enum_instance_ir_type(struct_type) {
                return Ok(ir);
            }
            return Ok("{ i64, i64 }".to_string());
        }
        Err(self.unresolved_layout_diagnostic(struct_type, "<aggregate>", value_type_id))
    }

    /// Where `field` lives inside `struct_type`: the GEP chain, its flat slot,
    /// its IR type and its semantic type when one is knowable.
    fn resolve_field_shape(
        &self,
        struct_type: &str,
        field: &str,
        value_type_id: Option<TypeId>,
        declared_fields: Option<Vec<(String, ShahinType)>>,
    ) -> Result<ResolvedField, String> {
        // 1. Built-in Option/Result through the canonical projection, which
        //    yields the exact (possibly multi-level) chain and the exact type.
        if let Some(canon) = self.resolve_canonical_by_struct_name(struct_type) {
            if let Some(proj) = canon.project_field(field) {
                let ir_type = if proj.is_tag {
                    SemanticArena::canonical_opt_res_tag_ir_type().to_string()
                } else {
                    self.shahin_type_to_ir(&proj.field_shahin_ty)
                };
                return Ok(ResolvedField {
                    gep_indices: proj.gep_indices.clone(),
                    slot: proj.gep_indices.first().copied().unwrap_or(0) as usize,
                    ir_type,
                    shahin_type: Some(proj.field_shahin_ty.clone()),
                });
            }
            // A builtin instance whose field the canonical layer does not project
            // falls through to the tagged ladder below, exactly as before.
        }

        // 2. User struct: slot and type come from one resolved layout.
        if let Some(fields) = self.user_struct_layout(struct_type, value_type_id, declared_fields) {
            if let Some(pos) = fields
                .iter()
                .position(|(name, _)| Self::arabic_name_eq(name, field))
            {
                let ty = fields[pos].1.clone();
                return Ok(ResolvedField {
                    gep_indices: vec![pos as u32],
                    slot: pos,
                    ir_type: self.shahin_type_to_ir(&ty),
                    shahin_type: Some(ty),
                });
            }
            // The layout resolved but the field is not in it. Naming slot 0
            // would read a different field, which is the bug this section exists
            // to kill.
            let declared: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
            return Err(format!(
                "[SH-IR-LAYOUT] field {:?} is not a field of {} (declared: {})",
                field,
                struct_type,
                declared.join(", ")
            ));
        }

        // 3. Tagged user enum: tag at 0, payload slots after it.
        if self.is_tagged_aggregate(struct_type) {
            if field == "tag" {
                return Ok(ResolvedField {
                    gep_indices: vec![0],
                    slot: 0,
                    ir_type: "i64".to_string(),
                    shahin_type: None,
                });
            }
            if field == "payload" || field == "data" {
                let ir_type = self
                    .enum_instance_slot_type(struct_type, 0)
                    .unwrap_or_else(|| "i64".to_string());
                return Ok(ResolvedField {
                    gep_indices: vec![1],
                    slot: 1,
                    ir_type,
                    shahin_type: None,
                });
            }
            // Payload slots are `data<N>`; slot 0 sits right after the tag, so
            // its GEP index is N + 1.
            if let Some(n) = field
                .strip_prefix("data")
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                let slot = n.parse::<usize>().unwrap_or(0);
                let ir_type = self
                    .enum_instance_slot_type(struct_type, slot)
                    .unwrap_or_else(|| "i64".to_string());
                return Ok(ResolvedField {
                    gep_indices: vec![(slot + 1) as u32],
                    slot: slot + 1,
                    ir_type,
                    shahin_type: None,
                });
            }
        }

        Err(self.unresolved_layout_diagnostic(struct_type, field, value_type_id))
    }

    /// Get struct IR type (e.g., "{ i32, i32 }")

    /// Split a built-in Option/Result instance name into its base name and its
    /// type arguments.
    ///
    /// Handles `enum_خيار<عدد>` / `enum_نتيجه<عدد, نص>`, which is the form the
    /// MIR constructors and match arms record as the `struct_type`.
    fn split_enum_instance(struct_type: &str) -> Option<(String, Vec<String>)> {
        let normalized = crate::trait_checker::normalize_arabic_name(struct_type);

        let rest = normalized.strip_prefix("enum_").unwrap_or(&normalized);

        let open = rest.find('<')?;

        if !rest.ends_with('>') {
            return None;
        }

        let base = rest[..open].trim().to_string();

        let args_src = &rest[open + 1..rest.len() - 1];

        // AO-NESTED-BUILTIN-ENUM-INSTANCE-01: a type argument may itself be a
        // builtin instance (`خيار<خيار<عدد>>`). Split on TOP-LEVEL commas only:
        // a naive split turned `خيار<نتيجه<عدد, نص>>` into two bogus arguments.
        let args: Vec<String> = if args_src.trim().is_empty() {
            Vec::new()
        } else {
            Self::split_top_level_type_args(args_src)
        };

        Some((base, args))
    }

    /// Split a generic argument list on commas that appear outside any `<…>`
    /// nesting. Whitespace around each argument is trimmed.
    fn split_top_level_type_args(src: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();

        let mut current = String::new();

        let mut depth: usize = 0;

        for ch in src.chars() {
            match ch {
                '<' => {
                    depth += 1;
                    current.push(ch);
                }
                '>' => {
                    depth = depth.saturating_sub(1);
                    current.push(ch);
                }
                ',' if depth == 0 => {
                    out.push(current.trim().to_string());
                    current.clear();
                }
                _ => current.push(ch),
            }
        }

        if !current.trim().is_empty() {
            out.push(current.trim().to_string());
        }

        out
    }

    /// Parse a recorded type-argument spelling into a `ShahinType`, recursively.
    ///
    /// AO-NESTED-BUILTIN-ENUM-INSTANCE-01: a nested builtin instance
    /// (`خيار<عدد>`, `نتيجه<عدد, نص>`) names a canonical aggregate, not an i64
    /// placeholder. Resolving it through the arena by name fails (instances are
    /// not registered by their spelling), so parse the spelling here and hand
    /// the resulting `ShahinType` to the canonical authority.
    fn parse_spelled_type(&self, spelling: &str) -> ShahinType {
        let normalized = spelling.trim().replace('\u{0647}', "\u{0629}");

        if let Some(tid) = self.type_arena.lookup_type_id_by_name(&normalized) {
            return self.type_arena.type_id_to_shahin_type(tid);
        }

        if let Some((base, args)) = Self::split_enum_instance(&normalized) {
            let base_norm = crate::trait_checker::normalize_arabic_name(&base);

            let is_optional = matches!(
                base_norm.as_str(),
                "خيار" | "اختياري" | "option" | "Optional"
            );

            let is_result = matches!(base_norm.as_str(), "نتيجه" | "نتيجة" | "result" | "Result");

            let parsed: Vec<ShahinType> = args.iter().map(|a| self.parse_spelled_type(a)).collect();

            if is_optional && parsed.len() == 1 {
                return ShahinType::Optional(Box::new(parsed.into_iter().next().unwrap()));
            }

            if is_result && parsed.len() == 2 {
                return ShahinType::Generic("نتيجه".to_string(), parsed);
            }
        }

        match crate::trait_checker::normalize_arabic_name(&normalized).as_str() {
            "عدد" | "number" | "Int64" | "i64" => ShahinType::Int64,
            "نص" | "String" | "str" => ShahinType::Str,
            "منطقي" | "Bool" | "bool" => ShahinType::Boolean,
            "عدد32" | "i32" | "Int32" => ShahinType::Int32,
            "عشوائي" | "Float64" | "double" | "float" | "float64" | "Float32" => {
                ShahinType::Float64
            }
            _ => ShahinType::Unknown,
        }
    }

    /// True when `struct_type` names a built-in Option/Result instance.
    fn is_builtin_enum_instance(struct_type: &str) -> bool {
        match Self::split_enum_instance(struct_type) {
            Some((base, _)) => matches!(
                crate::trait_checker::normalize_arabic_name(&base).as_str(),
                "خيار" | "اختياري" | "option" | "نتيجه" | "نتيجة" | "result"
            ),

            None => false,
        }
    }

    /// Resolve one recorded type-argument name (e.g. `عدد`, `نص`) to its IR type.
    ///
    /// The built-in primitive spellings are mapped directly: the arena does not
    /// necessarily register `عدد` as `Number`, and resolving it through the
    /// arena would silently degrade it to `i32` and disagree with every other
    /// `عدد` in the module.
    fn enum_arg_ir_type(&self, arg_name: &str) -> String {
        let normalized = crate::trait_checker::normalize_arabic_name(arg_name);

        let direct = match normalized.as_str() {
            "عدد" | "number" | "int" | "عدد_صحيح" => Some("i64"),
            "نص" | "str" | "string" => Some("i8*"),
            "حرف" | "char" => Some("i64"),
            "منطق" | "bool" | "boolean" => Some("i1"),
            "بايت" | "byte" | "u8" => Some("i8"),
            "عدد_صحيح_32" | "i32" => Some("i32"),
            "عدد_عشري" | "float" | "f64" => Some("double"),
            _ => None,
        };

        if let Some(ir) = direct {
            return ir.to_string();
        }

        // AO-NESTED-BUILTIN-ENUM-INSTANCE-01: a nested builtin instance is a
        // canonical tagged aggregate, never the i64 placeholder the old
        // name-lookup fallback produced (which put the outer tag one byte off
        // and made every nested match read the wrong discriminant).
        if Self::split_enum_instance(&normalized).is_some() {
            return self.shahin_type_to_ir(&self.parse_spelled_type(&normalized));
        }

        match self.type_arena.lookup_type_id_by_name(arg_name) {
            Some(tid) => self.shahin_type_to_ir(&self.type_arena.type_id_to_shahin_type(tid)),

            None => "i64".to_string(),
        }
    }

    /// Tagged aggregate for a built-in Option/Result type from its base name
    /// and type arguments. `None` when `name` is not a built-in Option/Result.
    fn builtin_enum_instance_ir_type(&self, name: &str, params: &[ShahinType]) -> Option<String> {
        use crate::trait_checker::normalize_arabic_name;
        let base = normalize_arabic_name(name);

        let is_optional = matches!(base.as_str(), "خيار" | "اختياري" | "option" | "Optional");
        let is_result = matches!(base.as_str(), "نتيجه" | "نتيجة" | "result" | "Result");

        if !is_optional && !is_result {
            return None;
        }

        // BLK-1: Build a temporary ShahinType so we can route through the
        // semantic_arena canonical single source of truth. User-defined
        // enums never reach here (is_optional / is_result already false).
        let shahin_ty = if is_optional {
            if params.len() != 1 {
                return None;
            }
            ShahinType::Optional(Box::new(params[0].clone()))
        } else {
            if params.len() != 2 {
                return None;
            }
            ShahinType::Generic(name.to_string(), params.to_vec())
        };

        if let Some(canon) = self.type_arena.canonical_opt_res_by_shahin_type(&shahin_ty) {
            return Some(canon.build_llvm_struct_type(|st| self.shahin_type_to_ir(st)));
        }

        // Legacy fallback (should not be reachable for builtins after the
        // short-circuit above; kept for defensive paranoia).
        let mut fields = vec!["i64".to_string()];
        for p in params {
            fields.push(self.shahin_type_to_ir(p));
        }
        Some(format!("{{ {} }}", fields.join(", ")))
    }

    /// The one true layout for a built-in Option/Result instance:
    /// consults semantic_arena for the canonical representation first,
    /// falls back to legacy name-parsing only when the name does not
    /// resolve to a registered builtin Optional / Result (user enums,
    /// which are OUT OF SCOPE for BLK-1).
    fn enum_instance_ir_type(&self, struct_type: &str) -> Option<String> {
        let normalized = struct_type.replace('\u{0647}', "\u{0629}");

        // BLK-1: Resolve the name to an arena TypeId and ask the canonical
        // single-source-of-truth layer in semantic_arena.rs for the layout.
        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized) {
            if let Some(canon) = self.type_arena.canonical_opt_res_by_type_id(type_id) {
                return Some(canon.build_llvm_struct_type(|st| self.shahin_type_to_ir(st)));
            }
        }

        // Also handle unregistered names via ShahinType reconstruction from
        // the `enum_<name>` string convention (used for transient builtin
        // instance names during lowering).
        if Self::is_builtin_enum_instance(struct_type) {
            if let Some((name, args)) = Self::split_enum_instance(struct_type) {
                let mut params: Vec<ShahinType> = Vec::with_capacity(args.len());
                for a in &args {
                    if let Some(tid) = self
                        .type_arena
                        .lookup_type_id_by_name(&a.replace('\u{0647}', "\u{0629}"))
                    {
                        params.push(self.type_arena.type_id_to_shahin_type(tid));
                    } else {
                        match crate::trait_checker::normalize_arabic_name(a).as_str() {
                            "عدد" | "number" | "Int64" | "i64" => params.push(ShahinType::Int64),
                            "نص" | "String" | "str" => params.push(ShahinType::Str),
                            "منطقي" | "Bool" | "bool" => params.push(ShahinType::Boolean),
                            _ => params.push(ShahinType::Unknown),
                        }
                    }
                }
                if let Some(ir) = self.builtin_enum_instance_ir_type(&name, &params) {
                    return Some(ir);
                }
            }
        }

        None
    }

    /// IR type of a payload slot of a built-in Option/Result instance.
    /// `data` / `data0` is the first type argument, `data1` the second, and so
    /// on; a slot beyond the declared arguments is `i64` (unused padding).
    fn enum_instance_slot_type(&self, struct_type: &str, slot: usize) -> Option<String> {
        if !Self::is_builtin_enum_instance(struct_type) {
            return None;
        }

        let (_, args) = Self::split_enum_instance(struct_type)?;

        Some(match args.get(slot) {
            Some(a) => self.enum_arg_ir_type(a),

            None => "i64".to_string(),
        })
    }

    // ══════════════════════════════════════════════════════════════════
    // BLK-1 Canonical Optional / Result projection helpers
    // Single-source-of-truth consumer layer: all projections for
    // builtin Optional / Result route through semantic_arena.rs via
    // these helpers.  User-defined enums fall back to legacy paths
    // (OUT OF SCOPE for BLK-1).
    // ══════════════════════════════════════════════════════════════════

    /// Resolve a `struct_type` name string (as used by MIR
    /// `StructConstruct` / `FieldAccess`) to the canonical
    /// `CanonicalOptResInfo` when the name denotes a builtin `Optional`
    /// or `Result`.  Returns `None` for user enums and anything else.
    fn resolve_canonical_by_struct_name(&self, struct_type: &str) -> Option<CanonicalOptResInfo> {
        use crate::trait_checker::normalize_arabic_name;

        let normalized = struct_type.replace('\u{0647}', "\u{0629}");

        // 1) Registered arena type id (authoritative path)
        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized) {
            if let Some(canon) = self.type_arena.canonical_opt_res_by_type_id(type_id) {
                return Some(canon);
            }
        }

        // 2) Transient `enum_<Name><T[,E]>` convention used for MIR-local
        //    builtin instances that are not yet registered by name.
        if Self::is_builtin_enum_instance(struct_type) {
            if let Some((name, args)) = Self::split_enum_instance(struct_type) {
                let base = normalize_arabic_name(&name);
                let is_optional =
                    matches!(base.as_str(), "خيار" | "اختياري" | "option" | "Optional");
                let is_result = matches!(base.as_str(), "نتيجه" | "نتيجة" | "result" | "Result");

                let mut params: Vec<ShahinType> = Vec::with_capacity(args.len());
                for a in &args {
                    // AO-NESTED-BUILTIN-ENUM-INSTANCE-01: the argument itself may
                    // be a builtin instance; parse the spelling recursively so a
                    // nested `خيار<خيار<عدد>>` keeps its inner aggregate layout
                    // instead of degrading the payload to `Unknown` (i64).
                    let parsed = self.parse_spelled_type(a);
                    params.push(parsed);
                }

                let shahin_ty = if is_optional && params.len() == 1 {
                    ShahinType::Optional(Box::new(params.remove(0)))
                } else if is_result && params.len() == 2 {
                    ShahinType::Generic(name, params)
                } else {
                    return None;
                };

                return self.type_arena.canonical_opt_res_by_shahin_type(&shahin_ty);
            }
        }

        None
    }

    /// Get the return type for a function by inspecting return statements

    /// M1-ABI-AUTHORITY / A.3: the LLVM return type comes from the canonical
    /// fact recorded at MIR construction (`MirFunction::return_type`).
    ///
    /// This function previously scanned `blocks` for a value-carrying
    /// `Terminator::Return` and, when it found none, returned the literal
    /// `"i64"`. That discarded the `Return { value: None }` signal that a void
    /// function actually carries, and fabricated an ABI for every function
    /// that does not return a value. Both are forbidden.
    ///
    /// A `None` return type means the canonical fact was never materialised;
    /// that is a hard error, not a licence to guess.
    fn get_function_return_type(&mut self, mir: &MirFunction) -> String {
        // Populate local_types from mir.locals first to ensure correct type lookup

        for (idx, local) in mir.locals.iter().enumerate() {
            let type_name = self.mir_type_to_ir(local.ty);

            self.local_types.insert(idx, type_name);
        }

        let canonical = match mir.return_type {
            Some(tid) => tid,
            None => {
                panic!(
                    "M1-ABI-AUTHORITY: no canonical return type recorded for function {:?}. \
                     This is a compiler bug: MirFunction::return_type must be populated at MIR \
                     construction from the SemanticArena function_registry. Refusing to guess a \
                     return type.",
                    mir.name
                );
            }
        };

        // Resolve through the arena so `ShahinType::Void` maps to "void" via
        // shahin_type_to_ir. The raw TypeId fallback is deliberately NOT used
        // here: it maps TypeId(0) to "i32" and would reintroduce a wrong type.
        match self.resolve_shahin_type(canonical) {
            Some(shahin_type) => self.shahin_type_to_ir(&shahin_type),
            None => panic!(
                "M1-ABI-AUTHORITY: canonical return type {:?} for function {:?} does not resolve \
                 to a semantic type. Refusing to fall back to a guessed type.",
                canonical, mir.name
            ),
        }
    }

    // set_function removed duplicate - kept correct definition later in file if needed

    fn generate_function_ir(&mut self, mir: &MirFunction) {
        // Function header - sanitize name for LLVM compatibility

        // Uses the consistent sanitize_name() helper to avoid double-prefixing.

        let raw_name = mir.name.clone().unwrap_or_else(|| "function".to_string());

        let func_name = self.sanitize_name(&raw_name);

        // First, populate local_types so get_function_return_type can access them

        // Initialize next register to use after locals

        self.next_reg = mir.locals.len();

        // Generate entry block with local declarations (but don't output yet)

        // We need local_types populated before get_function_return_type

        for (idx, local) in mir.locals.iter().enumerate() {
            let type_name = self.mir_type_to_ir(local.ty);

            self.locals.insert(idx, IrValue::Register(idx));

            self.local_types.insert(idx, type_name.clone());

            if let Some(shahin_ty) = self.resolve_shahin_type(local.ty) {
                self.local_shahin_types.insert(idx, shahin_ty.clone());
            }
        }

        // Get return type from function's return statements

        let return_type = self.get_function_return_type(mir);

        // Check if we should use sret for this function

        let use_sret = self.should_use_sret(mir);

        let sret_type = if use_sret {
            return_type.clone()
        } else {
            String::new()
        };

        // For sret, the function returns void; the struct is written through the sret pointer

        let func_return_type = if use_sret {
            "void".to_string()
        } else {
            return_type.clone()
        };

        // Generate function parameters

        // ast_to_mir.rs lays out locals as: local 0..N-1 = parameters, local N..M = temporaries

        // There is NO dedicated return slot at local 0.

        // For sret functions, we add a hidden first parameter (the sret pointer) that is NOT

        // a MIR local. It's only used at return time to store the result.

        let mut params_vec: Vec<String> = Vec::new();

        if use_sret {
            params_vec.push(format!("{}* sret({}) %sret_ptr", sret_type, sret_type));
        }

        for i in 0..mir.param_count {
            let mir_idx = i; // Parameters start from local 0 (no return slot)

            if mir_idx < mir.locals.len() {
                let local = &mir.locals[mir_idx];

                let type_name = self.mir_type_to_ir(local.ty);

                params_vec.push(format!("{} %param_{}", type_name, i));
            } else {
                params_vec.push(format!("i64 %param_{}", i));
            }
        }

        // Build params string

        let params_str = if params_vec.is_empty() {
            String::new()
        } else {
            params_vec.join(", ")
        };

        // Store sret info for use in return handling

        self.current_func_uses_sret = use_sret;

        self.current_return_type = if use_sret {
            sret_type.clone()
        } else {
            return_type.clone()
        };

        self.ir_lines.push(format!(
            "define {} @{}({}) {{",
            func_return_type, func_name, params_str
        ));

        // Generate entry block with local declarations

        self.ir_lines.push("entry:".to_string());

        // Clear param_locals for this function

        self.param_locals.clear();

        self.caller_borrow_locals.clear();

        self.local_read_facts = Some(Self::collect_local_read_facts(mir));
        self.current_block_idx = 0;
        self.current_stmt_idx = 0;

        // Allocate ALL locals (parameters + temporaries)

        // Parameters are locals 0..param_count-1, temporaries follow after

        for (idx, local) in mir.locals.iter().enumerate() {
            let type_name = self.mir_type_to_ir(local.ty);

            let alignment = self.get_alignment(&local.ty);

            self.ir_lines.push(format!(
                "  %{} = alloca {}, align {}",
                idx, type_name, alignment
            ));

            // If this is a parameter, store the parameter value into the alloca

            // local 0 -> param_0, local 1 -> param_1, etc.

            if idx < mir.param_count {
                self.ir_lines.push(format!(
                    "  store {} %param_{}, {}* %{}",
                    type_name, idx, type_name, idx
                ));

                // Mark this local as a parameter (should not be freed by Drop)

                self.param_locals.insert(idx);
            }
        }

        // A source local declared without an initialiser starts as an
        // indeterminate alloca. Zero it before any read: a null handle is a
        // defined value for every owned shape, and a zero scalar/pointer can
        // never free or print memory the program never wrote.
        for idx in Self::entry_zero_init_locals(mir) {
            let type_name = self.mir_type_to_ir(mir.locals[idx].ty);
            let zero = if type_name.trim_end().ends_with('*') {
                "null"
            } else {
                "zeroinitializer"
            };
            self.ir_lines.push(format!(
                "  store {} {}, {}* %{}",
                type_name, zero, type_name, idx
            ));
        }

        // S6 (AO-SH-OWNSEC-S6): the Arena carrier zero-initialises every
        // drop-eligible local slot at function entry so the null-checked
        // scope-exit drop sweep can never free an as-yet-unwritten slot
        // (branch-conditional and other uninitialised paths). Gated on the
        // Arena carrier (`typed_locals_count` is set only by `ArenaToMir`),
        // so the legacy AST carrier's codegen is byte-identical.
        //
        // D2-A (AO-OWNERSHIP-DROP-SCHEDULE-D1): the LEGACY AST carrier is the
        // carrier that *does* run the `Conditional` drop machinery, and its drops
        // are emitted UNGUARDED (`DropStyle::Conditional` pushes the drop
        // unconditionally; no drop flag is ever created in production). This
        // prologue used to be compiled out for exactly that carrier, so an
        // unguarded scope-exit `Drop` of a never-written slot could call
        // `shahin_free` on indeterminate alloca contents.
        //
        // The fix is the narrow AST-side complement of S6: every local this
        // function actually DESTROYS (`Instruction::Drop(place, ..)`) is
        // null-initialised at entry -- parameters excluded, because a parameter
        // slot already holds its argument and must never be clobbered. With the
        // slot starting null, the existing null-checked free turns a drop of a
        // never-written, moved-from or already-destroyed slot into a defined
        // no-op, independently of how the schedule placed that drop.
        let mut entry_null_targets: std::collections::BTreeSet<LocalId> =
            std::collections::BTreeSet::new();
        if mir.typed_locals_count > 0 {
            for idx in mir.param_count..mir.locals.len() {
                entry_null_targets.insert(idx);
            }
        } else {
            for block in &mir.blocks {
                for instr in &block.instructions {
                    if let Instruction::Drop(place, _) = instr {
                        let local = place.local();
                        if local >= mir.param_count {
                            entry_null_targets.insert(local);
                        }
                    }
                }
            }
        }

        for idx in entry_null_targets {
            if let Some(shahin_ty) = self.local_shahin_types.get(&idx).cloned() {
                if self.type_needs_null(&shahin_ty) {
                    let base_type = self.local_types.get(&idx).cloned().unwrap_or_default();
                    self.null_owned_value(idx, &base_type, &shahin_ty, &[0]);
                }
            }
        }

        // Branch to first block

        if !mir.blocks.is_empty() {
            let first_block_id = mir.blocks[0].id;

            self.ir_lines
                .push(format!("  br label %block_{}", first_block_id));
        }

        // Generate basic blocks

        for (block_idx, block) in mir.blocks.iter().enumerate() {
            self.generate_block_ir(block, block_idx);
        }

        self.ir_lines.push(String::new());

        // Close the function body

        self.ir_lines.push("}".to_string());
    }

    /// Generate IR for a basic block

    fn generate_block_ir(&mut self, block: &BasicBlock, block_idx: usize) {
        // Block label - properly indented

        self.ir_lines.push(format!("  block_{}:", block.id));

        self.current_block_idx = block_idx;

        // Generate instructions

        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            self.current_stmt_idx = stmt_idx;
            self.generate_instruction_ir(instr);
        }

        // Generate terminator

        self.current_stmt_idx = block.instructions.len();
        self.generate_terminator_ir(&block.terminator);
    }

    /// Generate IR for an instruction

    fn generate_instruction_ir(&mut self, instr: &Instruction) {
        match instr {
            Instruction::StorageLive(_local_id) => {

                // Mark beginning of lifetime - no LLVM instruction needed

                // These are just debug comments, disabled to keep IR clean
            }

            Instruction::StorageDead(_local_id) => {

                // No LLVM instruction needed for storage dead

                // These are just debug comments
            }

            Instruction::Assign(place, rvalue) => {
                self.generate_assign_ir(place, rvalue);
            }

            Instruction::Drop(place, _) => {
                let local_id = place.local();

                // A borrowed view of caller memory owns nothing: dropping it
                // would release an allocation the caller still holds.
                if self.caller_borrow_locals.contains(&local_id) {
                    return;
                }

                let local_type = self.local_types.get(&local_id).cloned().unwrap_or_default();

                let is_param = self.param_locals.contains(&local_id);

                if !is_param {
                    if !place.projection().is_empty() {
                        // Drop elaboration expands a partial aggregate drop into
                        // projected field drops. `place_to_string` is only a
                        // debug spelling for projected places, so resolve the
                        // actual field address/type before emitting drop glue.
                        let projected = self.resolve_projected_field_shahin_type(place);
                        let field_address = self.emit_field_address(place);
                        match (projected, field_address) {
                            (Some(field_shahin_type), Some((field_ptr, field_ir_type))) => {
                                self.emit_field_drops(
                                    &field_ptr,
                                    &field_ir_type,
                                    &field_shahin_type,
                                    local_id,
                                    &[0],
                                );
                            }
                            _ => {
                                self.backend_error = Some(format!(
                                    "unsupported projected drop: cannot resolve field path {:?} on local {}",
                                    place.projection(),
                                    local_id
                                ));
                            }
                        }
                    } else if let Some(shahin_type) =
                        self.local_shahin_types.get(&local_id).cloned()
                    {
                        // Spec 04_ownership.md §3.6: a raw pointer owns nothing.
                        // A scheduled drop is an ownership-schedule defect; emit
                        // no free and surface it (the OGA gate also rejects it).
                        if matches!(shahin_type, ShahinType::Pointer(_)) {
                            self.backend_error = Some(format!(
                                "internal ownership error: drop scheduled for non-owning raw pointer local {}",
                                local_id
                            ));
                        } else {
                            // Struct or known type - emit recursive field-level drops

                            let dest = self.place_to_string(place);

                            self.emit_field_drops(&dest, &local_type, &shahin_type, local_id, &[0]);
                        }
                    } else if local_type.contains('*') {
                        // Direct pointer type (no struct info available) - free as-is

                        let dest = self.place_to_string(place);

                        self.emit_pointer_drop(&dest, &local_type, local_id);
                    }
                }
            }
        }
    }

    fn emit_heap_handle_drop(
        &mut self,
        dest: &str,
        base_type: &str,
        field_ir_type: &str,
        gep_indices: &[u32],
        free_function: &str,
        array_element_type: Option<&ShahinType>,
    ) {
        let indices_str: String = gep_indices.iter().map(|i| format!(", i32 {}", i)).collect();
        let gep_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = getelementptr {}, {}* {} {}",
            gep_reg, base_type, base_type, dest, indices_str
        ));

        let load_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = load {}, {}* %{}",
            load_reg, field_ir_type, field_ir_type, gep_reg
        ));

        let i8ptr_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast {} %{} to i8*",
            i8ptr_reg, field_ir_type, load_reg
        ));

        let is_null_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = icmp eq i8* %{}, null",
            is_null_reg, i8ptr_reg
        ));

        let label_id = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  br i1 %{}, label %fdrop_skip_{}, label %fdrop_free_{}",
            is_null_reg, label_id, label_id
        ));
        self.ir_lines.push(format!("fdrop_free_{}:", label_id));
        if let Some(element_type) = array_element_type {
            self.emit_array_element_drops(i8ptr_reg, element_type);
        }
        self.ir_lines.push(format!(
            "  call void @{}(i8* %{})",
            free_function, i8ptr_reg
        ));
        self.ir_lines
            .push(format!("  br label %fdrop_skip_{}", label_id));
        self.ir_lines.push(format!("fdrop_skip_{}:", label_id));
        self.ir_lines.push(format!(
            "  store {} null, {}* %{}",
            field_ir_type, field_ir_type, gep_reg
        ));
    }

    fn emit_array_element_drops(&mut self, array_reg: usize, element_type: &ShahinType) {
        let boxed = Self::array_element_needs_boxing(element_type);
        if !self.type_needs_null(element_type) && !boxed {
            return;
        }

        let element_ir_type = self.shahin_type_to_ir(element_type);
        let index_slot = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = alloca i64, align 8", index_slot));
        self.ir_lines
            .push(format!("  store i64 0, i64* %{}", index_slot));

        let loop_id = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  br label %array_drop_cond_{}", loop_id));
        self.ir_lines.push(format!("array_drop_cond_{}:", loop_id));

        let index_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i64, i64* %{}", index_reg, index_slot));

        let length_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i64 @shahin_array_length(i8* %{})",
            length_reg, array_reg
        ));

        let has_next_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = icmp slt i64 %{}, %{}",
            has_next_reg, index_reg, length_reg
        ));

        self.ir_lines.push(format!(
            "  br i1 %{}, label %array_drop_body_{}, label %array_drop_done_{}",
            has_next_reg, loop_id, loop_id
        ));
        self.ir_lines.push(format!("array_drop_body_{}:", loop_id));

        let element_raw_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ptr(i8* %{}, i64 %{})",
            element_raw_reg, array_reg, index_reg
        ));

        let element_ptr_reg = self.next_reg;
        self.next_reg += 1;

        if boxed {
            // The slot holds an `i8*` box pointer, not the aggregate itself.
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to i8**",
                element_ptr_reg, element_raw_reg
            ));
            let box_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load i8*, i8** %{}",
                box_reg, element_ptr_reg
            ));
            let is_null_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = icmp eq i8* %{}, null",
                is_null_reg, box_reg
            ));
            self.ir_lines.push(format!(
                "  br i1 %{}, label %aboxd_skip_{}, label %aboxd_free_{}",
                is_null_reg, loop_id, loop_id
            ));
            self.ir_lines.push(format!("aboxd_free_{}:", loop_id));
            let box_ptr_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to {}*",
                box_ptr_reg, box_reg, element_ir_type
            ));
            self.emit_field_drops(
                &format!("%{}", box_ptr_reg),
                &element_ir_type,
                element_type,
                0,
                &[0],
            );
            self.ir_lines
                .push(format!("  call void @shahin_free(i8* %{})", box_reg));
            self.ir_lines
                .push(format!("  br label %aboxd_skip_{}", loop_id));
            self.ir_lines.push(format!("aboxd_skip_{}:", loop_id));
        } else {
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to {}*",
                element_ptr_reg, element_raw_reg, element_ir_type
            ));

            self.emit_field_drops(
                &format!("%{}", element_ptr_reg),
                &element_ir_type,
                element_type,
                0,
                &[0],
            );
        }

        let next_index_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = add i64 %{}, 1", next_index_reg, index_reg));
        self.ir_lines.push(format!(
            "  store i64 %{}, i64* %{}",
            next_index_reg, index_slot
        ));
        self.ir_lines
            .push(format!("  br label %array_drop_cond_{}", loop_id));
        self.ir_lines.push(format!("array_drop_done_{}:", loop_id));
    }

    /// B22 (D79): the element types for which this slice has positive recursive
    /// drop evidence. The older field-drop dispatcher contains additional
    /// branches, but their presence is not evidence that an explicit whole-array
    /// release may silently use them.
    fn array_release_element_supported(ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str => true,
            ShahinType::Array(element, _) => Self::array_release_element_supported(element),
            ShahinType::Struct(_, fields) => fields
                .iter()
                .all(|(_, field)| Self::array_release_element_supported(field)),
            ShahinType::Number
            | ShahinType::Float
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Void
            | ShahinType::Function(_, _)
            | ShahinType::UnsafeFunction(_, _)
            | ShahinType::Pointer(_)
            | ShahinType::Ref(_, _)
            | ShahinType::Send
            | ShahinType::Sync
            | ShahinType::TraitObject(_) => true,
            ShahinType::Optional(_)
            | ShahinType::Enum(_, _)
            | ShahinType::EnumVariant(_, _)
            | ShahinType::TypeVar(_)
            | ShahinType::Generic(_, _)
            | ShahinType::Future(_)
            | ShahinType::Region(_)
            | ShahinType::Unknown => false,
        }
    }

    /// B22: destroy the owned payloads of a canonical explicit 1D array release
    /// before the existing shallow `shahin_array_free`. The MIR/gate contract is
    /// unchanged: exactly one `Copy` of a whole local is the only hooked shape.
    fn emit_explicit_array_release_drops(
        &mut self,
        func_str: &str,
        args: &[Operand],
        args_str: &[String],
    ) {
        if func_str != "@shahin_array_free" {
            return;
        }
        let [Operand::Copy(type_id, place)] = args else {
            return;
        };
        if !place.is_simple() {
            return;
        }
        let Some(container_type) = self.resolve_shahin_type(*type_id) else {
            self.backend_error = Some(format!(
                "B22: explicit array release of local {} has an unresolved container type",
                place.local()
            ));
            return;
        };
        let ShahinType::Array(element_type, _) = container_type else {
            self.backend_error = Some(format!(
                "B22: explicit array release of local {} resolved to '{}', not an array",
                place.local(),
                container_type
            ));
            return;
        };
        if !Self::array_release_element_supported(&element_type) {
            self.backend_error = Some(format!(
                "B22: explicit array release of local {} has no proven deep-drop model for element type '{}'",
                place.local(),
                element_type
            ));
            return;
        }

        // Preserve primitive-array IR byte-for-byte: the shared sweep is a
        // no-op for these elements, so do not even emit an outer null branch.
        if !self.type_needs_null(&element_type) && !Self::array_element_needs_boxing(&element_type)
        {
            return;
        }

        let Some(array_value) = args_str.first() else {
            self.backend_error =
                Some("B22: canonical array release has no materialized array operand".to_string());
            return;
        };
        let Some(array_reg) = array_value
            .split_whitespace()
            .next_back()
            .and_then(|value| value.strip_prefix('%'))
            .and_then(|value| value.parse::<usize>().ok())
        else {
            self.backend_error = Some(format!(
                "B22: canonical array release operand is not an LLVM register: '{array_value}'"
            ));
            return;
        };

        // `shahin_array_length(NULL)` aborts. The shallow free accepts NULL, so
        // the typed sweep must retain that behavior before it reads the handle.
        let is_null_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = icmp eq i8* %{}, null",
            is_null_reg, array_reg
        ));
        let label_id = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  br i1 %{}, label %b22_release_skip_{}, label %b22_release_drop_{}",
            is_null_reg, label_id, label_id
        ));
        self.ir_lines
            .push(format!("b22_release_drop_{}:", label_id));
        self.emit_array_element_drops(array_reg, &element_type);
        self.ir_lines
            .push(format!("  br label %b22_release_skip_{}", label_id));
        self.ir_lines
            .push(format!("b22_release_skip_{}:", label_id));
    }

    /// Release the element an array store replaces when that element is itself
    /// an owning container handle. `shahin_array_set_owned` frees one
    /// descriptor with `shahin_free`, which for a nested array leaks the
    /// replaced buffer and its elements; this emits the element sweep plus
    /// `shahin_array_free` instead. It runs after the incoming handle has been
    /// deep-cloned, so releasing the old slot can never reach the new value.
    fn emit_array_slot_release(
        &mut self,
        array_arg: &str,
        index_arg: &str,
        element_type: &ShahinType,
    ) {
        if !self.type_needs_null(element_type) {
            return;
        }
        let Some(array_reg) = array_arg.strip_prefix("i8* ") else {
            return;
        };
        let Some(index_value) = index_arg.strip_prefix("i64 ") else {
            return;
        };
        let slot_raw = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ptr(i8* {}, i64 {})",
            slot_raw, array_reg, index_value
        ));
        let slot_typed = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast i8* %{} to i8**",
            slot_typed, slot_raw
        ));
        let old = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** %{}", old, slot_typed));
        let is_null = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = icmp eq i8* %{}, null", is_null, old));
        let tag = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  br i1 %{}, label %aslot_skip_{}, label %aslot_release_{}",
            is_null, tag, tag
        ));
        self.ir_lines.push(format!("aslot_release_{}:", tag));
        self.emit_array_element_drops(old, element_type);
        self.ir_lines
            .push(format!("  call void @shahin_array_free(i8* %{})", old));
        self.ir_lines
            .push(format!("  br label %aslot_skip_{}", tag));
        self.ir_lines.push(format!("aslot_skip_{}:", tag));
    }

    /// Element types the pointer-slot array ABI cannot represent. The runtime
    /// stores exactly one pointer-sized word per element, so a by-value
    /// aggregate (struct/enum/optional/result) is passed as a multi-word LLVM
    /// value to an `i8*` parameter — invalid IR — and even a pointer to the
    /// caller's stack temporary would dangle. Such elements therefore travel
    /// through the array as a heap BOX: the slot holds an `i8*` to a private
    /// allocation holding the aggregate. The box is cloned on the way in and
    /// released (fields first, then the allocation) when the slot is replaced
    /// or the array is destroyed.
    fn array_element_needs_boxing(ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Struct(..) | ShahinType::Enum(..) | ShahinType::Optional(_) => true,
            ShahinType::Generic(name, params) => {
                !ShahinType::is_builtin_collection_type(name, params.len())
            }
            _ => false,
        }
    }

    /// Allocate a heap box for `value` (an LLVM aggregate value), copy the
    /// value into it, then give every owning field an independent copy
    /// (`emit_clone_owned_value_inner`) so the box and the source never share
    /// an allocation. Returns the `%reg` naming the `i8*` box pointer.
    fn emit_aggregate_box(&mut self, value: &str, value_ir: &str, ty: &ShahinType) -> String {
        let size_ptr = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = getelementptr {}, {}* null, i32 1",
            size_ptr, value_ir, value_ir
        ));
        let size_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = ptrtoint {}* %{} to i64",
            size_reg, value_ir, size_ptr
        ));
        let box_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_malloc(i64 %{})",
            box_reg, size_reg
        ));
        let box_ptr = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast i8* %{} to {}*",
            box_ptr, box_reg, value_ir
        ));
        self.ir_lines.push(format!(
            "  store {} {}, {}* %{}",
            value_ir, value, value_ir, box_ptr
        ));
        let mut indices = vec![0u32];
        self.emit_clone_owned_value_inner(&format!("%{}", box_ptr), value_ir, ty, &mut indices);
        format!("%{}", box_reg)
    }

    /// Release the box held by `array[index]`: destroy its owning fields and
    /// free the allocation. A NULL slot (zero-initialised buffer, or a slot
    /// never written) is skipped.
    fn emit_array_box_slot_release(
        &mut self,
        array_arg: &str,
        index_arg: &str,
        element_type: &ShahinType,
    ) {
        let Some(array_reg) = array_arg.strip_prefix("i8* ") else {
            return;
        };
        let Some(index_value) = index_arg.strip_prefix("i64 ") else {
            return;
        };
        let slot_raw = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ptr(i8* {}, i64 {})",
            slot_raw, array_reg, index_value
        ));
        let slot_typed = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast i8* %{} to i8**",
            slot_typed, slot_raw
        ));
        let old = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** %{}", old, slot_typed));
        let is_null = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = icmp eq i8* %{}, null", is_null, old));
        let tag = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  br i1 %{}, label %abox_skip_{}, label %abox_release_{}",
            is_null, tag, tag
        ));
        self.ir_lines.push(format!("abox_release_{}:", tag));
        let element_ir_type = self.shahin_type_to_ir(element_type);
        let box_ptr = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast i8* %{} to {}*",
            box_ptr, old, element_ir_type
        ));
        self.emit_field_drops(
            &format!("%{}", box_ptr),
            &element_ir_type,
            element_type,
            0,
            &[0],
        );
        self.ir_lines
            .push(format!("  call void @shahin_free(i8* %{})", old));
        self.ir_lines.push(format!("  br label %abox_skip_{}", tag));
        self.ir_lines.push(format!("abox_skip_{}:", tag));
    }

    /// One-dimensional owning container handle stored as a pointer element.
    /// Element type of a one-dimensional owning container handle that can be
    /// stored as a pointer-sized element (an array or a 1-parameter builtin
    /// collection). Two-parameter collections (dict/result) do not use the
    /// pointer-element store path.
    fn nested_container_element(ty: &ShahinType) -> Option<ShahinType> {
        match ty {
            ShahinType::Array(inner, _) => Some((**inner).clone()),
            ShahinType::Generic(name, params)
                if params.len() == 1 && ShahinType::is_builtin_collection_type(name, 1) =>
            {
                Some(params[0].clone())
            }
            _ => None,
        }
    }

    /// Emit recursive field-level drops for a struct or pointer type
    fn emit_field_drops(
        &mut self,
        dest: &str,
        base_type: &str,
        shahin_type: &ShahinType,
        local_id: LocalId,
        gep_indices: &[u32],
    ) {
        match shahin_type {
            ShahinType::Struct(_, fields) => {
                for (i, (_field_name, field_ty)) in fields.iter().enumerate() {
                    let mut child_indices = gep_indices.to_vec();

                    child_indices.push(i as u32);

                    self.emit_field_drops(dest, base_type, field_ty, local_id, &child_indices);
                }
            }

            ShahinType::Str | ShahinType::Region(_) | ShahinType::Future(_) => {
                let field_ir_type = self.shahin_type_to_ir(shahin_type);
                self.emit_heap_handle_drop(
                    dest,
                    base_type,
                    &field_ir_type,
                    gep_indices,
                    "shahin_free",
                    None,
                );
            }

            ShahinType::Array(element_type, _) => {
                let field_ir_type = self.shahin_type_to_ir(shahin_type);
                self.emit_heap_handle_drop(
                    dest,
                    base_type,
                    &field_ir_type,
                    gep_indices,
                    "shahin_array_free",
                    Some(element_type),
                );
            }

            ShahinType::Generic(name, params)
                if ShahinType::is_builtin_collection_type(name, params.len()) =>
            {
                if ShahinType::is_builtin_collection_type(name, 1) {
                    self.emit_heap_handle_drop(
                        dest,
                        base_type,
                        "i8*",
                        gep_indices,
                        "shahin_array_free",
                        params.first(),
                    );
                } else {
                    self.emit_heap_handle_drop(
                        dest,
                        base_type,
                        "i8*",
                        gep_indices,
                        "shahin_dict_free",
                        None,
                    );
                }
            }

            // BLK-1: builtin Optional / Result — recursive field drop via
            // canonical SSoT layout (data before tag, tag=i1). Data payloads
            // may themselves own Strings/arrays/structs so recurse through
            // each inner slot with the canonical GEP index chain. Tag slot
            // (i1) does not own memory.
            ShahinType::Optional(inner) => {
                // canonical Optional: field[0] = data, field[1] = tag(i1)
                if self.type_needs_null(inner) {
                    let mut data_indices = gep_indices.to_vec();
                    data_indices.push(SemanticArena::canonical_data_field_idx());
                    self.emit_field_drops(dest, base_type, inner, local_id, &data_indices);
                }
            }
            // BLK-1: builtin Result encoded as Generic "نتيجة" / "result"
            // canonical Result: field[0] = {ok,err} aggregate (two sub-slots),
            // field[1] = tag(i1). Recurse through [0,0]=ok and [0,1]=err.
            ShahinType::Generic(gname, gparams) if gparams.len() == 2 => {
                if is_builtin_result_type_name(gname) {
                    let ok_ty = &gparams[0];
                    let err_ty = &gparams[1];
                    if self.type_needs_null(ok_ty) {
                        let mut ok_idx = gep_indices.to_vec();
                        ok_idx.push(SemanticArena::canonical_data_field_idx()); // field[0] = {ok,err}
                        ok_idx.push(0); // sub-slot 0 = ok
                        self.emit_field_drops(dest, base_type, ok_ty, local_id, &ok_idx);
                    }
                    if self.type_needs_null(err_ty) {
                        let mut err_idx = gep_indices.to_vec();
                        err_idx.push(SemanticArena::canonical_data_field_idx()); // field[0]
                        err_idx.push(1); // sub-slot 1 = err
                        self.emit_field_drops(dest, base_type, err_ty, local_id, &err_idx);
                    }
                }
            }

            ShahinType::Enum(_, variants) => {
                // S1b (`AO-RUNTIME-SOUNDNESS-01`): destroy the payload ONLY when the
                // ACTIVE variant owns it.
                //
                // The previous code said "Simplified: drop the data portion as a pointer"
                // and freed the payload slot unconditionally. For a variant whose payload is
                // a NUMBER that turned the number into a pointer:
                //
                //   %6 = load i64, i64* %payload
                //   %7 = inttoptr i64 %6 to i8*
                //   call void @shahin_free(i8* %7)      ; free((void*)42)
                //
                // Measured on `tests/features/test_generics_enum.wtd` (an enum with a number
                // variant and a text variant): STATUS_HEAP_CORRUPTION (0xc0000374).
                //
                // Layout assumed here is the one this code already assumed: field 1 is the
                // payload, field 0 is the discriminant.
                let mut owned_discriminants: Vec<i64> = Vec::new();
                let mut all_owned = !variants.is_empty();
                for v in variants.iter() {
                    let owns = v.fields.iter().any(|(_, t)| self.type_needs_null(t));
                    if owns {
                        owned_discriminants.push(v.discriminant);
                    } else {
                        all_owned = false;
                    }
                }

                if owned_discriminants.is_empty() {
                    // No variant owns a payload: there is nothing to destroy.
                } else {
                    let gep_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* {} , i32 0, i32 1",
                        gep_reg, base_type, base_type, dest
                    ));

                    let load_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines
                        .push(format!("  %{} = load i64, i64* %{}", load_reg, gep_reg));

                    let i8ptr_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = inttoptr i64 %{} to i8*",
                        i8ptr_reg, load_reg
                    ));

                    let not_null_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = icmp ne i64 %{}, 0",
                        not_null_reg, load_reg
                    ));

                    let cond_reg = if all_owned {
                        not_null_reg
                    } else {
                        let tag_ptr = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = getelementptr {}, {}* {} , i32 0, i32 0",
                            tag_ptr, base_type, base_type, dest
                        ));
                        let tag_val = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines
                            .push(format!("  %{} = load i64, i64* %{}", tag_val, tag_ptr));

                        let mut acc: Option<usize> = None;
                        for d in &owned_discriminants {
                            let eq = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  %{} = icmp eq i64 %{}, {}", eq, tag_val, d));
                            acc = Some(match acc {
                                None => eq,
                                Some(prev) => {
                                    let orr = self.next_reg;
                                    self.next_reg += 1;
                                    self.ir_lines
                                        .push(format!("  %{} = or i1 %{}, %{}", orr, prev, eq));
                                    orr
                                }
                            });
                        }
                        let tag_ok = acc.expect("owned discriminants is non-empty");
                        let both = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = and i1 %{}, %{}",
                            both, tag_ok, not_null_reg
                        ));
                        both
                    };

                    let label_id = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  br i1 %{}, label %fdrop_free_{}, label %fdrop_skip_{}",
                        cond_reg, label_id, label_id
                    ));
                    self.ir_lines.push(format!("fdrop_free_{}:", label_id));
                    self.ir_lines
                        .push(format!("  call void @shahin_free(i8* %{})", i8ptr_reg));
                    self.ir_lines
                        .push(format!("  store i64 0, i64* %{}", gep_reg));
                    self.ir_lines
                        .push(format!("  br label %fdrop_skip_{}", label_id));
                    self.ir_lines.push(format!("fdrop_skip_{}:", label_id));
                }
            }
            _ => {} // Primitives and other types don't need dropping
        }
    }

    /// Emit a drop for a direct pointer-typed local (i8* or similar)

    fn emit_pointer_drop(&mut self, dest: &str, local_type: &str, local_id: LocalId) {
        let ptr_reg = self.next_reg;

        self.next_reg += 1;

        self.ir_lines.push(format!(
            "  %{} = load {}, {}* {}",
            ptr_reg, local_type, local_type, dest
        ));

        let i8ptr_reg = self.next_reg;

        self.next_reg += 1;

        if local_type != "i8*" {
            self.ir_lines.push(format!(
                "  %{} = bitcast {} %{} to i8*",
                i8ptr_reg, local_type, ptr_reg
            ));
        } else {
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to i8*",
                i8ptr_reg, ptr_reg
            ));
        }

        let is_null_reg = self.next_reg;

        self.next_reg += 1;

        self.ir_lines.push(format!(
            "  %{} = icmp eq i8* %{}, null",
            is_null_reg, i8ptr_reg
        ));

        self.ir_lines.push(format!(
            "  br i1 %{}, label %drop_skip_{}, label %drop_free_{}",
            is_null_reg, local_id, local_id
        ));

        self.ir_lines.push(format!("drop_free_{}:", local_id));

        self.ir_lines
            .push(format!("  call void @shahin_free(i8* %{})", i8ptr_reg));

        self.ir_lines
            .push(format!("  br label %drop_skip_{}", local_id));

        self.ir_lines.push(format!("drop_skip_{}:", local_id));

        self.ir_lines.push(format!(
            "  store {} null, {}* {}",
            local_type, local_type, dest
        ));
    }

    fn type_needs_null(&self, ty: &ShahinType) -> bool {
        match ty {
            // Spec 04_ownership.md §3.6: raw pointers are Copy, non-owning
            // addresses. They are neither freed nor cleared on a "move".
            ShahinType::Str
            | ShahinType::Array(..)
            | ShahinType::Future(_)
            | ShahinType::Region(_) => true,

            ShahinType::Struct(_, fields) => fields
                .iter()
                .any(|(_, field_ty)| self.type_needs_null(field_ty)),

            ShahinType::Enum(_, variants) => variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|(_, field_ty)| self.type_needs_null(field_ty))
            }),

            ShahinType::Optional(inner) => self.type_needs_null(inner),

            ShahinType::Generic(name, params) => {
                ShahinType::is_builtin_collection_type(name, params.len())
                    || params.iter().any(|param| self.type_needs_null(param))
            }

            _ => false,
        }
    }

    /// An owned leaf this backend can only duplicate with `@shahin_strdup`.
    /// Arrays, enums, optionals and builtin containers own heap data but have
    /// no deep-copy helper, so a value of such a type taken from memory the
    /// callee does not own cannot be given an independent copy. Callers use
    /// this to fail closed instead of emitting two owners of one allocation.
    fn has_noncloneable_owned_leaf(&self, ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str => false,
            ShahinType::Struct(_, fields) => fields
                .iter()
                .any(|(_, field_ty)| self.has_noncloneable_owned_leaf(field_ty)),
            _ => self.type_needs_null(ty),
        }
    }

    /// Types this backend can duplicate into an independent owner: `نص` via
    /// `shahin_strdup`, a struct field-by-field, an array element-by-element
    /// through the typed array API. Everything else that owns heap data
    /// (enum, optional, builtin dict, region, future) has no deep copy and
    /// stays on the fail-closed partial-move path.
    fn type_deep_cloneable(&self, ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str => true,
            ShahinType::Struct(_, fields) => fields
                .iter()
                .all(|(_, field_ty)| self.type_deep_cloneable(field_ty)),
            ShahinType::Array(element, _) => self.type_deep_cloneable(element),
            _ => !self.type_needs_null(ty),
        }
    }

    /// Source locals that may be read before any instruction fully initialises
    /// them. A declaration without an initialiser (`متغير س: صندوق`) only emits
    /// `StorageLive`; the alloca keeps indeterminate bits, so reading the slot
    /// — a scalar, a raw pointer, a struct field, a string handle — is
    /// undefined and, for an owned shape, can print or free arbitrary memory.
    ///
    /// The entry block dominates every reachable block, so a full write there
    /// before the local's first read initialises it on every path. Anything
    /// else (read first, first mention in a later block, no mention at all)
    /// needs the defined zero initialiser.
    fn entry_zero_init_locals(mir: &MirFunction) -> std::collections::BTreeSet<LocalId> {
        fn read_operand(reads: &mut std::collections::BTreeSet<LocalId>, op: &Operand) {
            if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
                reads.insert(place.local());
            }
        }
        fn rvalue_reads(reads: &mut std::collections::BTreeSet<LocalId>, rvalue: &Rvalue) {
            match rvalue {
                Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                    read_operand(reads, op)
                }
                Rvalue::BinaryOp(_, _, left, right) => {
                    read_operand(reads, left);
                    read_operand(reads, right);
                }
                Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
                    reads.insert(place.local());
                }
                Rvalue::FieldAccess { object, .. } => read_operand(reads, object),
                Rvalue::StructConstruct { fields, .. } => {
                    for (_, op) in fields {
                        read_operand(reads, op);
                    }
                }
                Rvalue::VirtualCall {
                    receiver,
                    vtable,
                    args,
                    ..
                } => {
                    reads.insert(receiver.local());
                    reads.insert(vtable.local());
                    for arg in args {
                        read_operand(reads, arg);
                    }
                }
            }
        }

        // Per-local first event in the entry block: `true` = full write,
        // `false` = read. The read of an assignment's right-hand side happens
        // before the destination write, so `س = س` records the read.
        let mut first_event: std::collections::HashMap<LocalId, bool> =
            std::collections::HashMap::new();
        let mut reads: std::collections::BTreeSet<LocalId> = std::collections::BTreeSet::new();
        let Some(entry_block) = mir.blocks.iter().find(|block| block.id == mir.entry) else {
            return std::collections::BTreeSet::new();
        };
        for instruction in &entry_block.instructions {
            match instruction {
                Instruction::Assign(dest, rvalue) => {
                    let mut local_reads = std::collections::BTreeSet::new();
                    rvalue_reads(&mut local_reads, rvalue);
                    for local in local_reads {
                        reads.insert(local);
                        first_event.entry(local).or_insert(false);
                    }
                    first_event
                        .entry(dest.local())
                        .or_insert(dest.projection().is_empty());
                }
                Instruction::Drop(place, _) => {
                    reads.insert(place.local());
                    first_event.entry(place.local()).or_insert(false);
                }
                _ => {}
            }
        }
        match &entry_block.terminator {
            Terminator::SwitchInt { discr, .. } => {
                let mut local_reads = std::collections::BTreeSet::new();
                read_operand(&mut local_reads, discr);
                for local in local_reads {
                    reads.insert(local);
                    first_event.entry(local).or_insert(false);
                }
            }
            Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
                let mut local_reads = std::collections::BTreeSet::new();
                read_operand(&mut local_reads, func);
                for arg in args {
                    read_operand(&mut local_reads, arg);
                }
                for local in local_reads {
                    reads.insert(local);
                    first_event.entry(local).or_insert(false);
                }
            }
            Terminator::Return { value: Some(value) }
            | Terminator::Throw { value, .. }
            | Terminator::Yield { value, .. } => {
                let mut local_reads = std::collections::BTreeSet::new();
                read_operand(&mut local_reads, value);
                for local in local_reads {
                    reads.insert(local);
                    first_event.entry(local).or_insert(false);
                }
            }
            _ => {}
        }

        // Reads outside the entry block: any local first named there has no
        // dominating initialiser on the entry path.
        for block in &mir.blocks {
            if block.id == mir.entry {
                continue;
            }
            for instruction in &block.instructions {
                match instruction {
                    Instruction::Assign(_, rvalue) => rvalue_reads(&mut reads, rvalue),
                    Instruction::Drop(place, _) => {
                        reads.insert(place.local());
                    }
                    _ => {}
                }
            }
            match &block.terminator {
                Terminator::SwitchInt { discr, .. } => read_operand(&mut reads, discr),
                Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
                    read_operand(&mut reads, func);
                    for arg in args {
                        read_operand(&mut reads, arg);
                    }
                }
                Terminator::Return { value: Some(value) }
                | Terminator::Throw { value, .. }
                | Terminator::Yield { value, .. } => read_operand(&mut reads, value),
                _ => {}
            }
        }

        let mut needs_zero_init = std::collections::BTreeSet::new();
        for (idx, local) in mir.locals.iter().enumerate() {
            if idx < mir.param_count || local.name.is_none() || !reads.contains(&idx) {
                continue;
            }
            if first_event.get(&idx) != Some(&true) {
                needs_zero_init.insert(idx);
            }
        }
        needs_zero_init
    }

    /// Read mentions of every local in a function, plus the set of compiler
    /// temporaries (locals with no source name) and the block CFG. Drop and
    /// storage markers are not reads.
    fn collect_local_read_facts(mir: &MirFunction) -> LocalReadFacts {
        fn place(facts: &mut LocalReadFacts, block: usize, stmt: usize, p: &Place) {
            facts
                .locations
                .entry(p.local())
                .or_default()
                .push((block, stmt));
        }
        fn operand(facts: &mut LocalReadFacts, block: usize, stmt: usize, op: &Operand) {
            if let Operand::Copy(_, p) | Operand::Move(_, p) = op {
                place(facts, block, stmt, p);
            }
        }
        fn successors(term: &Terminator) -> Vec<BlockId> {
            match term {
                Terminator::Goto(target) | Terminator::DropAndContinue(_, target) => {
                    vec![*target]
                }
                Terminator::SwitchInt {
                    targets, otherwise, ..
                } => {
                    let mut out: Vec<BlockId> = targets.iter().map(|(_, target)| *target).collect();
                    out.push(*otherwise);
                    out
                }
                Terminator::Call { target, unwind, .. } => vec![*target, *unwind],
                Terminator::Throw {
                    catch_block,
                    cleanup_block,
                    ..
                } => vec![*catch_block, *cleanup_block],
                Terminator::Yield { resume, drop, .. } => {
                    let mut out = vec![*resume];
                    out.extend(drop.iter().copied());
                    out
                }
                Terminator::InlineAsm { target, unwind, .. } => {
                    let mut out = vec![*target];
                    out.extend(unwind.iter().copied());
                    out
                }
                Terminator::CoroutineDrop {
                    continue_target,
                    unwind_target,
                } => {
                    let mut out = vec![*continue_target];
                    out.extend(unwind_target.iter().copied());
                    out
                }
                Terminator::Break { target } | Terminator::Continue { target } => vec![*target],
                Terminator::Return { .. }
                | Terminator::Unreachable
                | Terminator::TailCall { .. } => Vec::new(),
            }
        }

        let mut facts = LocalReadFacts::default();
        for (block_idx, block) in mir.blocks.iter().enumerate() {
            facts.index_of.insert(block.id, block_idx);
            for (stmt_idx, instruction) in block.instructions.iter().enumerate() {
                let Instruction::Assign(_, rvalue) = instruction else {
                    continue;
                };
                match rvalue {
                    Rvalue::Use(_, op) | Rvalue::UnaryOp(_, _, op) | Rvalue::Cast(_, op, _) => {
                        operand(&mut facts, block_idx, stmt_idx, op)
                    }
                    Rvalue::BinaryOp(_, _, left, right) => {
                        operand(&mut facts, block_idx, stmt_idx, left);
                        operand(&mut facts, block_idx, stmt_idx, right);
                    }
                    Rvalue::Borrow(_, _, p) | Rvalue::Dereference(_, p) => {
                        place(&mut facts, block_idx, stmt_idx, p)
                    }
                    Rvalue::FieldAccess { object, .. } => {
                        operand(&mut facts, block_idx, stmt_idx, object)
                    }
                    Rvalue::StructConstruct { fields, .. } => {
                        for (_, op) in fields {
                            operand(&mut facts, block_idx, stmt_idx, op);
                        }
                    }
                    Rvalue::VirtualCall {
                        receiver,
                        vtable,
                        args,
                        ..
                    } => {
                        place(&mut facts, block_idx, stmt_idx, receiver);
                        place(&mut facts, block_idx, stmt_idx, vtable);
                        for arg in args {
                            operand(&mut facts, block_idx, stmt_idx, arg);
                        }
                    }
                }
            }
            let term_stmt = block.instructions.len();
            match &block.terminator {
                Terminator::SwitchInt { discr, .. } => {
                    operand(&mut facts, block_idx, term_stmt, discr)
                }
                Terminator::Call { func, args, .. } | Terminator::TailCall { func, args } => {
                    operand(&mut facts, block_idx, term_stmt, func);
                    for arg in args {
                        operand(&mut facts, block_idx, term_stmt, arg);
                    }
                }
                Terminator::Return { value: Some(value) }
                | Terminator::Throw { value, .. }
                | Terminator::Yield { value, .. } => {
                    operand(&mut facts, block_idx, term_stmt, value)
                }
                Terminator::InlineAsm { operands, .. } => {
                    for asm in operands {
                        match asm {
                            InlineAsmOperand::In { value, .. } => {
                                operand(&mut facts, block_idx, term_stmt, value)
                            }
                            InlineAsmOperand::InOut { in_value, .. } => {
                                operand(&mut facts, block_idx, term_stmt, in_value)
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        for block in &mir.blocks {
            let succ: Vec<usize> = successors(&block.terminator)
                .into_iter()
                .filter_map(|target| facts.index_of.get(&target).copied())
                .collect();
            facts.successors.push(succ);
        }

        facts.unnamed = mir
            .locals
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx >= mir.param_count)
            .map(|(idx, _)| idx)
            .collect();
        facts
    }

    /// A compiler temporary whose value no instruction reads again on any path
    /// from the current position. Transferring its contents therefore destroys
    /// nothing later code can observe; the scheduled `Drop` stays in place and
    /// becomes a null-check no-op once the slot is cleared.
    fn local_is_dead_after_transfer(&self, local: LocalId) -> bool {
        let Some(facts) = self.local_read_facts.as_ref() else {
            return false;
        };
        if !facts.unnamed.contains(&local) {
            return false;
        }
        let Some(reads) = facts.locations.get(&local) else {
            return true;
        };
        // Every block reachable from here (including this one): a read in any
        // of them after the transfer point means the value is still observed.
        let mut reachable = std::collections::HashSet::new();
        let mut stack = vec![self.current_block_idx];
        while let Some(block) = stack.pop() {
            if !reachable.insert(block) {
                continue;
            }
            if let Some(succ) = facts.successors.get(block) {
                stack.extend(succ.iter().copied());
            }
        }
        for &(block, stmt) in reads {
            if !reachable.contains(&block) {
                continue;
            }
            if block != self.current_block_idx || stmt > self.current_stmt_idx {
                return false;
            }
        }
        true
    }

    /// The Shahin type of a whole local or a field-qualified place, if the
    /// layout resolves.
    fn place_shahin_type(&self, place: &Place) -> Option<ShahinType> {
        if place.projection().is_empty() {
            self.local_shahin_types.get(&place.local()).cloned()
        } else {
            self.resolve_projected_field_shahin_type(place)
        }
    }

    /// Does the slot a reference names own a `نص` value? Only then does a
    /// store through the reference have to install a heap string; a scalar
    /// referent stores its bits as they are.
    fn place_referent_owns_string(&self, reference_place: &Place) -> bool {
        let Some(mut ty) = self.place_shahin_type(reference_place) else {
            return false;
        };
        while let ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) = ty {
            ty = *inner;
        }
        matches!(ty, ShahinType::Str)
    }

    /// A by-value parameter (or a field of one) is CALLER memory: the callee
    /// never owns what it names, and the caller's scope sweep releases it.
    /// A value taken out of such a place is therefore a borrow, whatever its
    /// MIR operand says. Before this rule the front end emitted `Move` for
    /// `إرجع س.محتوي`, `متغير ل = س.محتوي`, `متغير ب = س` and `متغير ب = أ`
    /// inside a callee; the backend stored the borrowed pointer into an owned
    /// destination and the callee's scope drop released it, so the caller's
    /// drop released the same allocation again (measured: STATUS_HEAP_CORRUPTION
    /// 0xc0000374 in `probe_param_str_bind`, `probe_param_field_bind`,
    /// `probe_param_struct_bind` and `probe_struct_param_escape`).
    fn place_root_is_parameter(&self, place: &Place) -> bool {
        self.param_locals.contains(&place.local())
    }

    /// An owned STRING named through a parameter: an owning destination needs
    /// its own `shahin_strdup` of it.
    fn borrowed_string_place(&self, place: &Place) -> bool {
        self.place_root_is_parameter(place)
            && matches!(self.place_shahin_type(place), Some(ShahinType::Str))
    }

    /// An owning aggregate (a struct with drop-eligible fields) named whole
    /// through a parameter: a copy of it must deep-copy the owned strings.
    fn borrowed_owned_aggregate(&self, place: &Place) -> Option<ShahinType> {
        if !self.place_root_is_parameter(place) || !place.projection().is_empty() {
            return None;
        }
        let ty = self.place_shahin_type(place)?;
        if matches!(ty, ShahinType::Struct(_, _)) && self.type_needs_null(&ty) {
            Some(ty)
        } else {
            None
        }
    }

    /// A `return` of a string borrowed from a by-value parameter must hand the
    /// caller a fresh duplicate: the caller still owns and drops the original
    /// (measured before this rule: `دالة نفس(أ: نص) -> نص { إرجع أ }` and
    /// `إرجع س.محتوي` both ended in STATUS_HEAP_CORRUPTION at teardown).
    fn borrowed_string_return_reg(
        &mut self,
        val: &Operand,
        func_return_type: &str,
        is_sret: bool,
    ) -> Option<String> {
        if func_return_type != "i8*" || is_sret {
            return None;
        }
        let place = match val {
            Operand::Copy(_, place) | Operand::Move(_, place) => place,
            _ => return None,
        };
        if !self.borrowed_string_place(place) {
            return None;
        }
        let loaded = if place.projection().is_empty() {
            let load_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load i8*, i8** %{}",
                load_reg,
                place.local()
            ));
            format!("%{}", load_reg)
        } else {
            self.operand_to_string(val)
        };
        let dup_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_strdup(i8* {})",
            dup_reg, loaded
        ));
        Some(format!("%{}", dup_reg))
    }

    /// Deep-clone an owned ARRAY held in `place` and return the register
    /// holding the independent copy. A `return` of caller memory (a by-value
    /// parameter or a borrowed view of one) must hand the caller its own
    /// owner: the caller still drops the aggregate it passed in.
    fn caller_owned_array_return_clone_reg(&mut self, place: &Place) -> Option<String> {
        let ty = self.place_shahin_type(place)?;
        let ShahinType::Array(element, _) = ty else {
            return None;
        };
        let handle = if place.projection().is_empty() {
            let load_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load i8*, i8** %{}",
                load_reg,
                place.local()
            ));
            format!("%{}", load_reg)
        } else if place
            .projection()
            .iter()
            .all(|p| matches!(p, Projection::Field(_)))
        {
            let (field_ptr, field_ty) = self.emit_field_address(place)?;
            let load_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load {}, {}* {}",
                load_reg, field_ty, field_ty, field_ptr
            ));
            format!("%{}", load_reg)
        } else {
            return None;
        };
        Some(self.emit_array_handle_clone_value(&handle, &element))
    }

    fn null_moved_place(&mut self, place: &Place) {
        let Place::Local {
            local, projection, ..
        } = place;

        if self.param_locals.contains(local) {
            return;
        }

        let local_type = self
            .local_types
            .get(local)
            .cloned()
            .unwrap_or_else(|| "i32".to_string());

        if let Some(shahin_type) = self.local_shahin_types.get(local).cloned() {
            if projection.is_empty() {
                if self.type_needs_null(&shahin_type) {
                    self.null_owned_value(*local, &local_type, &shahin_type, &[0]);
                }
            } else if projection.iter().all(|p| matches!(p, Projection::Field(_))) {
                if let Some(field_type) = self.resolve_projected_field_shahin_type(place) {
                    if self.type_needs_null(&field_type) {
                        let base_type = self.local_shahin_types.get(local);
                        if matches!(
                            base_type,
                            Some(ShahinType::Pointer(_) | ShahinType::Ref(_, _))
                        ) {
                            self.backend_error = Some(format!(
                                "unsupported move: cannot clear owning field path {:?} through indirect local {}",
                                projection, local
                            ));
                        } else {
                            let mut indices = vec![0];
                            indices.extend(projection.iter().filter_map(|p| match p {
                                Projection::Field(index) => Some(*index as u32),
                                _ => None,
                            }));
                            self.null_owned_value(*local, &local_type, &field_type, &indices);
                        }
                    }
                } else {
                    self.backend_error = Some(format!(
                        "unsupported move: cannot resolve owned field path {:?} on local {}",
                        projection, local
                    ));
                }
            } else {
                self.backend_error = Some(format!(
                    "unsupported move: cannot clear projected source path {:?} on local {}",
                    projection, local
                ));
            }
        } else if local_type.contains('*') {
            if projection.is_empty() {
                self.ir_lines.push(format!(
                    "  store {} null, {}* %{}",
                    local_type, local_type, local
                ));
            } else {
                self.backend_error = Some(format!(
                    "unsupported move: missing type metadata for projected source path {:?} on local {}",
                    projection, local
                ));
            }
        }
    }

    fn null_owned_value(
        &mut self,

        local_id: LocalId,

        base_type: &str,

        ty: &ShahinType,

        indices: &[u32],
    ) {
        match ty {
            ShahinType::Str
            | ShahinType::Array(..)
            | ShahinType::Future(_)
            | ShahinType::Region(_) => {
                self.null_owned_field(local_id, base_type, &self.shahin_type_to_ir(ty), indices);
            }

            ShahinType::Struct(_, fields) => {
                for (field_index, (_, field_ty)) in fields.iter().enumerate() {
                    if self.type_needs_null(field_ty) {
                        let mut child_indices = indices.to_vec();

                        child_indices.push(field_index as u32);

                        self.null_owned_value(local_id, base_type, field_ty, &child_indices);
                    }
                }
            }

            ShahinType::Enum(_, variants) => {
                if variants.iter().any(|variant| {
                    variant
                        .fields
                        .iter()
                        .any(|(_, field_ty)| self.type_needs_null(field_ty))
                }) {
                    let data_reg = self.next_reg;

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* %{} , i32 0, i32 1",
                        data_reg, base_type, base_type, local_id
                    ));

                    self.ir_lines
                        .push(format!("  store i64 0, i64* %{}", data_reg));
                }
            }

            ShahinType::Optional(inner) => {
                if self.type_needs_null(inner) {
                    // BLK-1: canonical Optional — field[0]=data, field[1]=tag(i1).
                    let mut child_indices = indices.to_vec();

                    child_indices.push(SemanticArena::canonical_data_field_idx());

                    self.null_owned_value(local_id, base_type, inner, &child_indices);

                    let mut flag_indices = indices.to_vec();

                    flag_indices.push(SemanticArena::canonical_tag_field_idx());

                    let flag_reg = self.next_reg;

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* %{} {}",
                        flag_reg,
                        base_type,
                        base_type,
                        local_id,
                        flag_indices
                            .iter()
                            .map(|i| format!(", i32 {}", i))
                            .collect::<String>()
                    ));

                    self.ir_lines
                        .push(format!("  store i1 false, i1* %{}", flag_reg));
                }
            }
            ShahinType::Generic(name, params)
                if ShahinType::is_builtin_collection_type(name, params.len()) =>
            {
                self.null_owned_field(local_id, base_type, "i8*", indices);
            }
            // BLK-1: builtin Result Generic("نتيجة"/"result", [ok, err]) —
            // canonical Result layout is { {ok,err}, i1 }.  So data0→[0,0],
            // data1→[0,1], tag→[1].  Generic blanket below (same indices for
            // every param) would corrupt Result fields, so we special-case
            // Result first then fall through to the legacy blanket only for
            // true user-generics (OUT OF SCOPE / unaffected by BLK-1).
            ShahinType::Generic(gname, gparams) if gparams.len() == 2 => {
                if is_builtin_result_type_name(gname) {
                    let ok_ty = &gparams[0];
                    let err_ty = &gparams[1];
                    // Null each inner data payload with the proper nested GEP chain
                    if self.type_needs_null(ok_ty) {
                        let mut ok_idx = indices.to_vec();
                        ok_idx.push(SemanticArena::canonical_data_field_idx()); // field[0] = {ok,err}
                        ok_idx.push(0);
                        self.null_owned_value(local_id, base_type, ok_ty, &ok_idx);
                    }
                    if self.type_needs_null(err_ty) {
                        let mut err_idx = indices.to_vec();
                        err_idx.push(SemanticArena::canonical_data_field_idx()); // field[0]
                        err_idx.push(1);
                        self.null_owned_value(local_id, base_type, err_ty, &err_idx);
                    }
                    // Null the tag slot (i1, does not own memory, but we want
                    // canonical None/Err-initialization parity with Optional).
                    let mut flag_indices = indices.to_vec();
                    flag_indices.push(SemanticArena::canonical_tag_field_idx());
                    let flag_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* %{} {}",
                        flag_reg,
                        base_type,
                        base_type,
                        local_id,
                        flag_indices
                            .iter()
                            .map(|i| format!(", i32 {}", i))
                            .collect::<String>()
                    ));
                    self.ir_lines
                        .push(format!("  store i1 false, i1* %{}", flag_reg));
                } else {
                    // Non-Result 2-param generic — legacy blanket
                    for param in gparams {
                        if self.type_needs_null(param) {
                            self.null_owned_value(local_id, base_type, param, indices);
                        }
                    }
                }
            }

            ShahinType::Generic(_, params) => {
                for param in params {
                    if self.type_needs_null(param) {
                        self.null_owned_value(local_id, base_type, param, indices);
                    }
                }
            }

            _ => {}
        }
    }

    fn null_owned_field(
        &mut self,

        local_id: LocalId,

        base_type: &str,

        field_type: &str,

        indices: &[u32],
    ) {
        let indices_str: String = indices.iter().map(|i| format!(", i32 {}", i)).collect();

        let gep_reg = self.next_reg;

        self.next_reg += 1;

        self.ir_lines.push(format!(
            "  %{} = getelementptr {}, {}* %{} {}",
            gep_reg, base_type, base_type, local_id, indices_str
        ));

        self.ir_lines.push(format!(
            "  store {} null, {}* %{}",
            field_type, field_type, gep_reg
        ));
    }

    /// Deep-copy any owned string leaves of a struct value already stored at

    /// `dest_ptr` (a pointer of type `base_ir_ty`), leaving the source intact.

    /// This gives field-access / struct-copy results their own heap copies so

    /// both the result and the source can be dropped independently without

    /// double-frees. `gep_indices` is the GEP path from `dest_ptr` (callers

    /// pass `[0]`; nested field indexes are appended here).

    fn clone_owned_strings_in_place(
        &mut self,

        dest_ptr: &str,

        base_ir_ty: &str,

        shahin_ty: &ShahinType,

        gep_indices: &mut Vec<u32>,
    ) {
        match shahin_ty {
            ShahinType::Str => {
                let indices_str: String =
                    gep_indices.iter().map(|i| format!(", i32 {}", i)).collect();

                let gep_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = getelementptr {}, {}* {} {}",
                    gep_reg, base_ir_ty, base_ir_ty, dest_ptr, indices_str
                ));

                let load_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines
                    .push(format!("  %{} = load i8*, i8** %{}", load_reg, gep_reg));

                let dup_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = call i8* @shahin_strdup(i8* %{})",
                    dup_reg, load_reg
                ));

                self.ir_lines
                    .push(format!("  store i8* %{}, i8** %{}", dup_reg, gep_reg));
            }

            ShahinType::Struct(_, fields) => {
                for (field_index, (_, field_ty)) in fields.iter().enumerate() {
                    if self.type_needs_null(field_ty) {
                        gep_indices.push(field_index as u32);

                        self.clone_owned_strings_in_place(
                            dest_ptr,
                            base_ir_ty,
                            field_ty,
                            gep_indices,
                        );

                        gep_indices.pop();
                    }
                }
            }

            _ => {}
        }
    }

    /// Deep-copy the owned value at `dest_ptr` (a slot of `base_ir_ty` reached
    /// through `gep_indices`) so the destination and its source are independent
    /// owners. Returns `false`, emitting no IR at all, when the type has no
    /// deep-copy implementation here.
    fn emit_clone_owned_value(
        &mut self,
        dest_ptr: &str,
        base_ir_ty: &str,
        shahin_ty: &ShahinType,
        gep_indices: &mut Vec<u32>,
    ) -> bool {
        if !self.type_deep_cloneable(shahin_ty) {
            return false;
        }
        self.emit_clone_owned_value_inner(dest_ptr, base_ir_ty, shahin_ty, gep_indices);
        true
    }

    fn emit_clone_owned_value_inner(
        &mut self,
        dest_ptr: &str,
        base_ir_ty: &str,
        shahin_ty: &ShahinType,
        gep_indices: &mut Vec<u32>,
    ) {
        match shahin_ty {
            ShahinType::Str => {
                let indices_str: String =
                    gep_indices.iter().map(|i| format!(", i32 {}", i)).collect();
                let gep_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = getelementptr {}, {}* {} {}",
                    gep_reg, base_ir_ty, base_ir_ty, dest_ptr, indices_str
                ));
                let load_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines
                    .push(format!("  %{} = load i8*, i8** %{}", load_reg, gep_reg));
                let dup_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = call i8* @shahin_strdup(i8* %{})",
                    dup_reg, load_reg
                ));
                self.ir_lines
                    .push(format!("  store i8* %{}, i8** %{}", dup_reg, gep_reg));
            }

            ShahinType::Struct(_, fields) => {
                for (field_index, (_, field_ty)) in fields.iter().enumerate() {
                    if self.type_needs_null(field_ty) {
                        gep_indices.push(field_index as u32);
                        self.emit_clone_owned_value_inner(
                            dest_ptr,
                            base_ir_ty,
                            field_ty,
                            gep_indices,
                        );
                        gep_indices.pop();
                    }
                }
            }

            ShahinType::Array(element_ty, _) => {
                self.emit_array_deep_clone(dest_ptr, base_ir_ty, element_ty, gep_indices);
            }

            _ => {}
        }
    }

    /// Duplicate an array handle currently held in `src_reg` (a value, not a
    /// slot) and return the register holding the independent fresh handle.
    /// Used when a container store must own its own copy of an array element.
    fn emit_array_handle_clone(&mut self, src_reg: usize, element_ty: &ShahinType) -> String {
        self.emit_array_handle_clone_value(&format!("%{}", src_reg), element_ty)
    }

    /// Duplicate an array handle VALUE (an `i8*` expression) into an
    /// independent descriptor and return the fresh handle as `%<reg>`.
    fn emit_array_handle_clone_value(
        &mut self,
        src_value: &str,
        element_ty: &ShahinType,
    ) -> String {
        let slot = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = alloca i8*, align 8", slot));
        self.ir_lines
            .push(format!("  store i8* {}, i8** %{}", src_value, slot));
        let mut indices = vec![0u32];
        self.emit_array_deep_clone(&format!("%{}", slot), "i8*", element_ty, &mut indices);
        let fresh = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** %{}", fresh, slot));
        format!("%{}", fresh)
    }

    /// Replace the array handle in the destination slot with a new descriptor
    /// holding byte-copies of every element, then deep-clone each copied
    /// element in place so nested owned payloads are independent too. The
    /// source descriptor is left untouched.
    fn emit_array_deep_clone(
        &mut self,
        dest_ptr: &str,
        base_ir_ty: &str,
        element_ty: &ShahinType,
        gep_indices: &mut Vec<u32>,
    ) {
        let indices_str: String = gep_indices.iter().map(|i| format!(", i32 {}", i)).collect();
        let slot = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = getelementptr {}, {}* {} {}",
            slot, base_ir_ty, base_ir_ty, dest_ptr, indices_str
        ));

        let old = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** %{}", old, slot));

        let is_null = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = icmp eq i8* %{}, null", is_null, old));

        let tag = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  br i1 %{}, label %array_clone_skip_{}, label %array_clone_alloc_{}",
            is_null, tag, tag
        ));

        self.ir_lines.push(format!("array_clone_alloc_{}:", tag));
        let length = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i64 @shahin_array_length(i8* %{})",
            length, old
        ));
        let element_size = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i64 @shahin_array_element_size(i8* %{})",
            element_size, old
        ));
        let fresh = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_new_typed(i64 %{}, i64 %{})",
            fresh, length, element_size
        ));
        self.ir_lines
            .push(format!("  store i8* %{}, i8** %{}", fresh, slot));

        let index_slot = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = alloca i64, align 8", index_slot));
        self.ir_lines
            .push(format!("  store i64 0, i64* %{}", index_slot));
        self.ir_lines
            .push(format!("  br label %array_clone_cond_{}", tag));

        self.ir_lines.push(format!("array_clone_cond_{}:", tag));
        let index = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i64, i64* %{}", index, index_slot));
        let has_next = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = icmp slt i64 %{}, %{}",
            has_next, index, length
        ));
        self.ir_lines.push(format!(
            "  br i1 %{}, label %array_clone_body_{}, label %array_clone_done_{}",
            has_next, tag, tag
        ));

        self.ir_lines.push(format!("array_clone_body_{}:", tag));
        let source_raw = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ptr(i8* %{}, i64 %{})",
            source_raw, old, index
        ));
        let dest_raw = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ptr(i8* %{}, i64 %{})",
            dest_raw, fresh, index
        ));
        self.ir_lines.push(format!(
            "  call void @shahin_array_copy_in(i8* %{}, i64 %{}, i8* %{}, i64 %{})",
            fresh, index, source_raw, element_size
        ));

        if Self::array_element_needs_boxing(element_ty) {
            // A boxed element is a pointer to a private aggregate; copying the
            // word would make both arrays share one box (and double-free it
            // later). Give the destination its own box with independent
            // owning fields. A NULL source slot leaves the (zero-initialised)
            // destination slot NULL.
            let element_ir_type = self.shahin_type_to_ir(element_ty);
            let source_slot = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to i8**",
                source_slot, source_raw
            ));
            let source_box = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load i8*, i8** %{}",
                source_box, source_slot
            ));
            let box_is_null = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = icmp eq i8* %{}, null",
                box_is_null, source_box
            ));
            self.ir_lines.push(format!(
                "  br i1 %{}, label %array_clone_box_skip_{}, label %array_clone_box_copy_{}",
                box_is_null, tag, tag
            ));
            self.ir_lines.push(format!("array_clone_box_copy_{}:", tag));
            let source_value_ptr = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to {}*",
                source_value_ptr, source_box, element_ir_type
            ));
            let source_value = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load {}, {}* %{}",
                source_value, element_ir_type, element_ir_type, source_value_ptr
            ));
            let fresh_box = self.emit_aggregate_box(
                &format!("%{}", source_value),
                &element_ir_type,
                element_ty,
            );
            let dest_slot = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to i8**",
                dest_slot, dest_raw
            ));
            self.ir_lines
                .push(format!("  store i8* {}, i8** %{}", fresh_box, dest_slot));
            self.ir_lines
                .push(format!("  br label %array_clone_box_skip_{}", tag));
            self.ir_lines.push(format!("array_clone_box_skip_{}:", tag));
        } else if self.type_needs_null(element_ty) {
            let element_ir_type = self.shahin_type_to_ir(element_ty);
            let element_ptr = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = bitcast i8* %{} to {}*",
                element_ptr, dest_raw, element_ir_type
            ));
            let mut element_indices = vec![0u32];
            self.emit_clone_owned_value_inner(
                &format!("%{}", element_ptr),
                &element_ir_type,
                element_ty,
                &mut element_indices,
            );
        }

        let next_index = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = add i64 %{}, 1", next_index, index));
        self.ir_lines
            .push(format!("  store i64 %{}, i64* %{}", next_index, index_slot));
        self.ir_lines
            .push(format!("  br label %array_clone_cond_{}", tag));
        self.ir_lines.push(format!("array_clone_done_{}:", tag));
        self.ir_lines
            .push(format!("  br label %array_clone_skip_{}", tag));
        self.ir_lines.push(format!("array_clone_skip_{}:", tag));
    }

    /// Null owned subfields of a struct that are NOT deep-copied (arrays,

    /// enums, optionals, pointers, ...), following `indices` from the local's

    /// base type. `Str` leaves are skipped: those are cloned instead, so the

    /// source keeps them. Preserves single ownership for non-cloneable payloads.

    fn null_noncloneable_owned_fields(
        &mut self,

        local_id: LocalId,

        base_type: &str,

        shahin_ty: &ShahinType,

        indices: &mut Vec<u32>,
    ) {
        match shahin_ty {
            ShahinType::Struct(_, fields) => {
                for (field_index, (_, field_ty)) in fields.iter().enumerate() {
                    if self.type_needs_null(field_ty) {
                        indices.push(field_index as u32);

                        self.null_noncloneable_owned_fields(local_id, base_type, field_ty, indices);

                        indices.pop();
                    }
                }
            }

            ShahinType::Str => {}

            _ => {
                self.null_owned_value(local_id, base_type, shahin_ty, indices);
            }
        }
    }

    /// The element type named by an element place: the array local's element,
    /// or the element of the array held by the last field of the prefix.
    ///
    /// Returns `None` for any shape the backend cannot address, before a single
    /// instruction is emitted, so a caller that fails closed leaves no IR
    /// behind.
    fn element_place_type(&self, place: &Place) -> Option<ShahinType> {
        let (last, prefix) = place.projection().split_last()?;
        if !matches!(last, Projection::Index(_)) {
            return None;
        }

        let mut shahin_ty = self.local_shahin_types.get(&place.local())?.clone();
        while let ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) = shahin_ty {
            shahin_ty = *inner;
        }
        for projection in prefix {
            let Projection::Field(index) = projection else {
                return None;
            };
            let ShahinType::Struct(_, fields) = &shahin_ty else {
                return None;
            };
            shahin_ty = fields.get(*index as usize)?.1.clone();
            while let ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) = shahin_ty {
                shahin_ty = *inner;
            }
        }
        match shahin_ty {
            // AO-ARENA-BOXED-ELEMENT-BORROW-01 (measured 2026-11-10): only an
            // inline element slot holds the element value itself. A boxed
            // aggregate slot holds a pointer, and `shahin_array_element_ref`
            // hands back the address of that POINTER — a referent of the wrong
            // kind that corrupted the heap when the arena borrowed
            // `&متحرك حسابات[0]` over `[حساب; 2]`. The carrier now refuses
            // this place; this guard is the backend's own last line of defense,
            // and it rejects before a single instruction is emitted.
            ShahinType::Array(inner, _) if inner.is_inline_array_element() => Some(*inner),
            _ => None,
        }
    }

    /// Address of an element slot, for a place whose LAST projection is a
    /// runtime `Index` (`[Field*, Index]`).
    ///
    /// This is the one path that can address an `Index` projection;
    /// `emit_field_address` refuses it. The index is read from the MIR local
    /// the lowering materialised it into, and the slot address comes from
    /// `shahin_array_element_ref`, which refuses a null descriptor or an
    /// out-of-range index instead of handing out a null referent.
    ///
    /// Every rejection happens before any IR is emitted.
    fn emit_element_address(&mut self, place: &Place) -> Option<(String, String)> {
        let (last, prefix) = place.projection().split_last()?;
        let Projection::Index(index_local) = last else {
            return None;
        };

        let element_ty = self.element_place_type(place)?;
        let element_ir = self.shahin_type_to_ir(&element_ty);

        let (slot_address, slot_ty) = if prefix.is_empty() {
            let local = place.local();
            let slot_ty = self
                .local_types
                .get(&local)
                .cloned()
                .unwrap_or_else(|| "i64".to_string());
            (format!("%{}", local), slot_ty)
        } else {
            let base = Place::Local {
                local: place.local(),
                projection: prefix.to_vec(),
            };
            self.emit_field_address(&base)?
        };
        // Only an array handle slot can be indexed; anything else would call
        // the runtime with a non-descriptor.
        if slot_ty != "i8*" {
            return None;
        }

        let handle = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** {}", handle, slot_address));

        let index = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i64, i64* %{}", index, index_local));

        let raw = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i8* @shahin_array_element_ref(i8* %{}, i64 %{})",
            raw, handle, index
        ));

        let typed = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = bitcast i8* %{} to {}*",
            typed, raw, element_ir
        ));
        Some((format!("%{}", typed), element_ir))
    }

    /// Emit a getelementptr chain that computes the address of a projected

    /// field place. Only supports pure `Field` projections (e.g. `s.field`

    /// and nested `s.a.b`); returns the address register string.

    fn emit_field_address(&mut self, place: &Place) -> Option<(String, String)> {
        let Place::Local {
            local, projection, ..
        } = place;

        if projection.is_empty() {
            return None;
        }

        // A leading Deref explicitly selects the pointee of a reference local;
        // the remaining path must be fields. For compatibility, a field-only
        // path rooted at Ref<T> continues to mean an implicit pointee access.
        let (explicit_deref, field_projection) =
            if matches!(projection.first(), Some(Projection::Deref)) {
                (true, &projection[1..])
            } else {
                (false, projection.as_slice())
            };
        if field_projection.is_empty()
            || field_projection
                .iter()
                .any(|p| !matches!(p, Projection::Field(_)))
        {
            return None;
        }

        let mut ptr = format!("%{}", local);

        let mut shahin_ty = self.local_shahin_types.get(local).cloned();

        let mut ir_ty = self
            .local_types
            .get(local)
            .cloned()
            .unwrap_or_else(|| "i64".to_string());

        // If the base local holds a reference/pointer (e.g. a `&T` parameter,

        // which is lowered to ShahinType::Pointer in MIR), first load the

        // pointer value out of the slot, then walk fields on the pointed-to

        // struct type. Without this the GEP treats the pointer type itself as

        // the struct element type and llc rejects the indices.

        let pointer_backed_borrow = matches!(
            shahin_ty,
            Some(ShahinType::Ref(_, _)) | Some(ShahinType::Pointer(_))
        );
        if explicit_deref && !pointer_backed_borrow {
            return None;
        }
        let mut pending_pointer_pointee = None;
        if let Some(ShahinType::Pointer(inner)) = shahin_ty.as_ref() {
            pending_pointer_pointee = Some((**inner).clone());
            let load_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = load {}, {}* {}",
                load_reg, ir_ty, ir_ty, ptr
            ));
            ptr = format!("%{}", load_reg);
            ir_ty = self.shahin_type_to_ir(inner);
            shahin_ty = Some((**inner).clone());
        }

        if pointer_backed_borrow {
            let reference_local_type = self.local_types.get(local)?.clone();
            let reference_ty = self.local_shahin_types.get(local)?.clone();
            let mut pointee_type = match reference_ty {
                ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => (*inner).clone(),
                _ => return None,
            };
            let mut pointer_value = if let Some(pointer_pointee) = pending_pointer_pointee.take() {
                // The pointer value was already loaded above (`ptr` names that
                // register). Rebuilding it from `next_reg` would name a
                // register that has not been defined yet, so the GEP would
                // reference itself.
                pointee_type = pointer_pointee;
                ptr.clone()
            } else if reference_local_type.ends_with('*') {
                let load_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = load {}, {}* {}",
                    load_reg, reference_local_type, reference_local_type, ptr
                ));
                format!("%{}", load_reg)
            } else if reference_local_type == "i64" {
                let load_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines
                    .push(format!("  %{} = load i64, i64* {}", load_reg, ptr));
                let typed_ptr = self.next_reg;
                self.next_reg += 1;
                let pointee_ir_type = self.shahin_type_to_ir(&pointee_type);
                self.ir_lines.push(format!(
                    "  %{} = inttoptr i64 %{} to {}*",
                    typed_ptr, load_reg, pointee_ir_type
                ));
                format!("%{}", typed_ptr)
            } else {
                return None;
            };
            // Walk the WHOLE field chain on the pointee. Stopping after the
            // first field made a nested store (`&x` base, `ر.د.اسم = …`) name
            // the intermediate struct address, so the value was written into
            // the wrong slot.
            for projection in field_projection {
                let Projection::Field(index) = projection else {
                    return None;
                };
                while let ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) = &pointee_type {
                    pointee_type = (**inner).clone();
                }
                let ShahinType::Struct(_, fields) = &pointee_type else {
                    return None;
                };
                let (_, field_type) = fields.get(*index as usize)?;
                let struct_ir_type = self.shahin_type_to_ir(&pointee_type);
                let gep_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = getelementptr {}, {}* {}, i32 0, i32 {}",
                    gep_reg, struct_ir_type, struct_ir_type, pointer_value, index
                ));
                pointer_value = format!("%{}", gep_reg);
                pointee_type = field_type.clone();
            }
            let ir_ty = self.shahin_type_to_ir(&pointee_type);
            return Some((pointer_value, ir_ty));
        }

        let projection_depth = field_projection.len();
        for (position, projection) in field_projection.iter().enumerate() {
            let Projection::Field(index) = projection else {
                return None;
            };
            let ShahinType::Struct(_, fields) = shahin_ty.as_ref()? else {
                return None;
            };
            let (_, field_ty) = fields.get(*index as usize)?;
            let struct_ir_ty = ir_ty.clone();
            let reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = getelementptr {}, {}* {}, i32 0, i32 {}",
                reg, struct_ir_ty, struct_ir_ty, ptr, index
            ));
            ptr = format!("%{}", reg);
            ir_ty = self.shahin_type_to_ir(field_ty);
            shahin_ty = Some(field_ty.clone());

            // A pointer-typed INTERMEDIATE field (`(*س.ع).اسم` where `س.ع` is
            // `مؤشر<نقطه>`) needs its value loaded before the next GEP; without
            // the load the GEP treats the pointer slot itself as the pointee
            // struct. Only when a further field follows -- at the last level the
            // slot address IS the store target, so dereferencing there would
            // write through the pointer instead of overwriting it.
            if position + 1 < projection_depth {
                while let Some(ShahinType::Pointer(inner) | ShahinType::Ref(inner, _)) =
                    shahin_ty.as_ref()
                {
                    let pointee = (**inner).clone();
                    if ir_ty.ends_with('*') {
                        let load_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* {}",
                            load_reg, ir_ty, ir_ty, ptr
                        ));
                        ptr = format!("%{}", load_reg);
                    } else if ir_ty == "i64" {
                        let load_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines
                            .push(format!("  %{} = load i64, i64* {}", load_reg, ptr));
                        let typed_ptr = self.next_reg;
                        self.next_reg += 1;
                        let pointee_ir = self.shahin_type_to_ir(&pointee);
                        self.ir_lines.push(format!(
                            "  %{} = inttoptr i64 %{} to {}*",
                            typed_ptr, load_reg, pointee_ir
                        ));
                        ptr = format!("%{}", typed_ptr);
                    } else {
                        return None;
                    }
                    ir_ty = self.shahin_type_to_ir(&pointee);
                    shahin_ty = Some(pointee);
                }
            }
        }
        Some((ptr, ir_ty))
    }

    /// Generate a store through a projected field place: `obj.field = value`.

    fn generate_field_store_ir(&mut self, place: &Place, rvalue: &Rvalue) {
        if let Some((field_ptr, _field_ty)) = self.emit_field_address(place) {
            if let Rvalue::Use(_, operand) = rvalue {
                let value_type = self.operand_to_type(operand);

                let src = self.operand_to_string(operand);

                if let Operand::Constant(_, Constant::String(s)) = operand {
                    // S1 (`AO-RUNTIME-SOUNDNESS-01`): a string LITERAL is a pointer into
                    // read-only data (`.rdata`). Storing it straight into an owning field
                    // leaves the field pointing there, and the struct's destructor later
                    // calls `shahin_free` on it -- freeing a non-heap pointer, i.e.
                    // STATUS_HEAP_CORRUPTION (0xc0000374). Measured on
                    // `tests/b23_probe_ambig.sha`: `ص.محتوى = "ب"` stored `@.str.1` and the
                    // single destructor freed it.
                    //
                    // The non-projected `Rvalue::Use` path already strdup()s a string
                    // constant; the field-store path must do the same, otherwise the same
                    // program is sound or unsound depending on WHICH slot receives it.
                    let global_name = format!("@.str.{}", self.global_strings.len());

                    let len = s.len() + 1;

                    self.global_strings.push((global_name.clone(), s.clone()));

                    let ptr_var = format!("%fptr_{}", self.ir_lines.len());

                    self.ir_lines.push(format!(
                        "  {} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                        ptr_var, len, len, global_name
                    ));

                    let heap_var = format!("%fheap_{}", self.ir_lines.len());

                    self.ir_lines.push(format!(
                        "  {} = call i8* @shahin_strdup(i8* {})",
                        heap_var, ptr_var
                    ));

                    self.ir_lines
                        .push(format!("  store i8* {}, i8** {}", heap_var, field_ptr));
                } else if matches!(operand, Operand::Constant(_, _)) {
                    self.ir_lines.push(format!(
                        "  store {} {}, {}* {}",
                        value_type, src, value_type, field_ptr
                    ));
                } else {
                    let source_place = match operand {
                        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p),
                        _ => None,
                    };

                    // `operand_to_string` already materializes a projected
                    // place (e.g. `س.محتوي`) into a value register; emitting a
                    // second `load` would dereference that value as an address
                    // (0xc0000005). Only a whole local is still an address.
                    let source_operand =
                        if source_place.map_or(false, |p| !p.projection().is_empty()) {
                            src
                        } else {
                            let load_reg = self.next_reg;

                            self.next_reg += 1;

                            let src_type = self.operand_to_type(operand);

                            self.ir_lines.push(format!(
                                "  %{} = load {}, {}* {}",
                                load_reg, src_type, src_type, src
                            ));

                            format!("%{}", load_reg)
                        };

                    // An owning field must not receive a borrow: a string
                    // read out of a by-value parameter is duplicated, and the
                    // parameter is never nulled (the caller still drops it).
                    let stored_operand =
                        if source_place.map_or(false, |p| self.borrowed_string_place(p)) {
                            let dup_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = call i8* @shahin_strdup(i8* {})",
                                dup_reg, source_operand
                            ));
                            format!("%{}", dup_reg)
                        } else {
                            source_operand
                        };

                    self.ir_lines.push(format!(
                        "  store {} {}, {}* {}",
                        value_type, stored_operand, value_type, field_ptr
                    ));

                    if let Operand::Move(_, p) = operand {
                        if !self.place_root_is_parameter(p) {
                            self.null_moved_place(p);
                        }
                    }
                }
            }
        }
    }

    /// Store the RHS of a `*ptr = value` assignment through a pointer value
    /// held in `ptr_reg`. `ptr_type` is the loaded pointer's IR type; an `i64`
    /// slot is an integer-encoded pointer and needs `inttoptr` first.
    ///
    /// `referent_owns_string` says the slot being written owns a `نص` value.
    /// The store must then install a HEAP string, exactly like an assignment to
    /// an owned local does: a literal's static global would otherwise be freed
    /// by the slot's destructor (measured: STATUS_HEAP_CORRUPTION 0xc0000374 in
    /// `*س = "ت"` for both a plain string local and an array element).
    fn emit_pointer_store(
        &mut self,
        ptr_reg: String,
        ptr_type: String,
        rvalue: &Rvalue,
        referent_owns_string: bool,
    ) {
        let value_type = match rvalue {
            Rvalue::Use(_, op) => self.operand_to_type(op),
            _ => "i64".to_string(),
        };

        let actual_ptr = if ptr_type == "i64" {
            let inttoptr_reg = self.next_reg;
            self.next_reg += 1;
            self.ir_lines.push(format!(
                "  %{} = inttoptr i64 {} to {}*",
                inttoptr_reg, ptr_reg, value_type
            ));
            format!("%{}", inttoptr_reg)
        } else {
            ptr_reg
        };

        let Rvalue::Use(_, operand) = rvalue else {
            return;
        };
        let value_type = self.operand_to_type(operand);
        // A `Move` out of storage this function owns hands the handle over;
        // every other store into an owning string slot needs its own heap copy
        // (a literal has no owner, and caller memory keeps its own).
        let needs_dup = referent_owns_string
            && !matches!(operand, Operand::Move(_, place) if !self.place_root_is_parameter(place));
        let src = self.operand_to_string(operand);
        if matches!(operand, Operand::Constant(_, _)) {
            let stored = if needs_dup {
                let dup_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = call i8* @shahin_strdup(i8* {})",
                    dup_reg, src
                ));
                format!("%{}", dup_reg)
            } else {
                src
            };
            self.ir_lines.push(format!(
                "  store {} {}, {}* {}",
                value_type, stored, value_type, actual_ptr
            ));
        } else {
            let load_val_reg = self.next_reg;
            self.next_reg += 1;
            let src_type = self.operand_to_type(operand);
            self.ir_lines.push(format!(
                "  %{} = load {}, {}* {}",
                load_val_reg, src_type, src_type, src
            ));
            let stored = if needs_dup {
                let dup_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = call i8* @shahin_strdup(i8* %{})",
                    dup_reg, load_val_reg
                ));
                format!("%{}", dup_reg)
            } else {
                format!("%{}", load_val_reg)
            };
            self.ir_lines.push(format!(
                "  store {} {}, {}* {}",
                value_type, stored, value_type, actual_ptr
            ));
            if let Operand::Move(_, place) = operand {
                self.null_moved_place(place);
            }
        }
    }

    /// Generate IR for assignment

    fn generate_assign_ir(&mut self, place: &Place, rvalue: &Rvalue) {
        // Projected field store: `obj.field = value`. Lower to a getelementptr

        // chain on the base local's alloca, then store the RHS through it.

        // The generic path below treats the destination as a plain local slot

        // and would emit an invalid `%N.[Field(K)]` operand for field places.

        let field_projection = if matches!(place.projection().first(), Some(Projection::Deref)) {
            &place.projection()[1..]
        } else {
            place.projection()
        };
        if !field_projection.is_empty()
            && field_projection
                .iter()
                .all(|p| matches!(p, Projection::Field(_)))
        {
            self.generate_field_store_ir(place, rvalue);
            return;
        }

        // Handle dereference assignment: *ptr = value
        // The place has a Deref projection, meaning we need to:
        // 1. Load the pointer value from the reference variable
        // 2. Store the RHS value through that pointer

        let Place::Local {
            local, projection, ..
        } = place;

        // Pointer store through a field-carried handle: `*س.ع = value`. The
        // place is `(base local, Field* then Deref)`; compute the field's
        // address, load the pointer it holds, then store through it. Without
        // this the generic fallback would name a bogus `%N.[Field]` operand,
        // and the AST→MIR lowering would have written into a dead temporary.
        if let Some(deref_at) = projection
            .iter()
            .position(|p| matches!(p, Projection::Deref))
        {
            // The pointer store below writes through the whole value at the
            // pointer, so it can only represent a dereference as the final
            // step of a field path. Anything after it would be dropped.
            if deref_at + 1 != projection.len()
                || projection[..deref_at]
                    .iter()
                    .any(|p| !matches!(p, Projection::Field(_)))
            {
                self.backend_error = Some(format!(
                    "unsupported pointer store: projection {:?} on local {}",
                    projection, local
                ));
                return;
            }
            if deref_at > 0 {
                let pointer_place = Place::Local {
                    local: *local,
                    projection: projection[..deref_at].to_vec(),
                };
                let Some((slot, slot_ty)) = self.emit_field_address(&pointer_place) else {
                    self.backend_error = Some(format!(
                        "unsupported pointer store: cannot resolve field path {:?} on local {}",
                        pointer_place.projection(),
                        pointer_place.local()
                    ));
                    return;
                };
                let ptr_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = load {}, {}* {}",
                    ptr_reg, slot_ty, slot_ty, slot
                ));
                self.emit_pointer_store(
                    format!("%{}", ptr_reg),
                    slot_ty,
                    rvalue,
                    self.place_referent_owns_string(&pointer_place),
                );
                return;
            }
        }

        if projection.len() == 1 && matches!(projection[0], Projection::Deref) {
            let ptr_local = *local;

            let ptr_type = self
                .local_types
                .get(&ptr_local)
                .cloned()
                .unwrap_or_else(|| "i64".to_string());

            // Load the pointer value from the reference variable

            let ptr_reg = self.next_reg;

            self.next_reg += 1;

            self.ir_lines.push(format!(
                "  %{} = load {}, {}* %{}",
                ptr_reg, ptr_type, ptr_type, ptr_local
            ));

            let referent = self.place_referent_owns_string(&Place::local_only(ptr_local));
            self.emit_pointer_store(format!("%{}", ptr_reg), ptr_type, rvalue, referent);

            return;
        }

        // P0-a defense in depth: the projections handled above are the only
        // ones this backend can address. Anything left (Index, ConstantIndex,
        // Subslice, Downcast, or Deref followed by more projections) has no
        // storage identity here, and `place_to_string` would emit an invalid
        // operand instead of a store.
        if !place.projection().is_empty() {
            self.backend_error = Some(format!(
                "unsupported assignment place: projection {:?} on local {}",
                place.projection(),
                place.local()
            ));
            return;
        }

        let dest = self.place_to_string(place);

        // Get the type for this place

        let place_type = self
            .local_types
            .get(&place.local())
            .cloned()
            .unwrap_or_else(|| "i32".to_string());

        match rvalue {
            Rvalue::Use(_, operand) => {
                let move_place = if let Operand::Move(_, place) = operand {
                    Some(place.clone())
                } else {
                    None
                };

                if let Operand::Copy(_, source) | Operand::Move(_, source) = operand {
                    if !source.projection().is_empty() {
                        if self.caller_borrow_locals.contains(&source.local())
                            || (self.place_root_is_parameter(source)
                                && self.place_shahin_type(source).map_or(false, |ty| {
                                    self.type_needs_null(&ty)
                                        && self.has_noncloneable_owned_leaf(&ty)
                                }))
                        {
                            self.backend_error = Some(format!(
                                "cannot copy caller-owned field {:?} into an owned local {}: \
                                 its type has no deep-copy implementation (array/enum/optional)",
                                source.projection(),
                                place.local()
                            ));
                            return;
                        }
                        let Some((source_ptr, source_type)) = self.emit_field_address(source)
                        else {
                            self.backend_error = Some(format!(
                                "unsupported projected transfer: cannot resolve source path {:?} on local {}",
                                source.projection(), source.local()
                            ));
                            return;
                        };
                        if source_type != place_type {
                            self.backend_error = Some(format!(
                                "projected transfer type mismatch: source {:?} has {}, destination local {} has {}",
                                source.projection(), source_type, place.local(), place_type
                            ));
                            return;
                        }
                        let load_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* {}",
                            load_reg, source_type, source_type, source_ptr
                        ));
                        // A field of a by-value parameter is caller memory. The
                        // callee may copy it into a local, but that local must
                        // own its own allocation: the caller still drops the
                        // field. A `Move` out of a parameter cannot null the
                        // source (it belongs to the caller), so it is a copy.
                        let stored_reg = if self.borrowed_string_place(source) {
                            let dup_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = call i8* @shahin_strdup(i8* %{})",
                                dup_reg, load_reg
                            ));
                            dup_reg
                        } else {
                            load_reg
                        };
                        self.ir_lines.push(format!(
                            "  store {} %{}, {}* {}",
                            source_type, stored_reg, source_type, dest
                        ));
                        if move_place.is_some() && !self.place_root_is_parameter(source) {
                            self.null_moved_place(source);
                        }
                        return;
                    }
                }

                let src = self.operand_to_string(operand);

                // Check if this is a string constant - need to heap-allocate

                if let Operand::Constant(_, Constant::String(s)) = operand {
                    let global_name = format!("@.str.{}", self.global_strings.len());

                    let len = s.len() + 1;

                    self.global_strings.push((global_name.clone(), s.clone()));

                    let ptr_var = format!("%ptr_{}", self.ir_lines.len());

                    self.ir_lines.push(format!(
                        "  {} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                        ptr_var, len, len, global_name
                    ));

                    let heap_var = format!("%heap_str_{}", self.ir_lines.len());

                    self.ir_lines.push(format!(
                        "  {} = call i8* @shahin_strdup(i8* {})",
                        heap_var, ptr_var
                    ));

                    self.ir_lines.push(format!(
                        "  store i8* {}, {}* {}",
                        heap_var, place_type, dest
                    ));
                } else if matches!(operand, Operand::Constant(_, _)) {
                    // For constants, store directly without loading

                    // But need to handle struct types specially - store each field

                    if place_type.starts_with('{') && place_type.ends_with('}') {
                        // This is a struct type - need to initialize field by field

                        // For simple case of { i64, i64 } with integer constant, store to first field

                        if let Operand::Constant(_, Constant::Int(n)) = operand {
                            // Store the integer to the first field (tag)

                            let field_reg = self.next_reg;

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  %{} = getelementptr {}, {}* {}, i32 0, i32 0",
                                field_reg, place_type, place_type, dest
                            ));

                            self.ir_lines
                                .push(format!("  store i64 {}, i64* %{}", n, field_reg));

                            // If value is non-zero, also store to second field (data)

                            if *n != 0 {
                                let field_reg2 = self.next_reg;

                                self.next_reg += 1;

                                self.ir_lines.push(format!(
                                    "  %{} = getelementptr {}, {}* {}, i32 0, i32 1",
                                    field_reg2, place_type, place_type, dest
                                ));

                                self.ir_lines
                                    .push(format!("  store i64 {}, i64* %{}", n, field_reg2));
                            }
                        } else {
                            // For other constant types, just store directly (may fail for structs)

                            self.ir_lines.push(format!(
                                "  store {} {}, {}* {}",
                                place_type, src, place_type, dest
                            ));
                        }
                    } else {
                        // Not a struct - store directly

                        self.ir_lines.push(format!(
                            "  store {} {}, {}* {}",
                            place_type, src, place_type, dest
                        ));
                    }
                } else {
                    // For Copy/Move operands, we need to load the value first, then store

                    // This handles both scalar values and struct values

                    let source_place = match operand {
                        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.clone()),
                        _ => None,
                    };

                    if let Some(source) = &source_place {
                        // Caller memory owns what it names, and a borrowed
                        // view owns nothing. Neither can be installed into an
                        // owned local without a deep copy.
                        let caller_owned = self.place_root_is_parameter(source)
                            && self.place_shahin_type(source).map_or(false, |ty| {
                                self.type_needs_null(&ty) && self.has_noncloneable_owned_leaf(&ty)
                            });
                        if self.caller_borrow_locals.contains(&source.local()) || caller_owned {
                            self.backend_error = Some(format!(
                                "cannot copy caller-owned value of local {} into an owned local \
                                 {}: its type has no deep-copy implementation \
                                 (array/enum/optional)",
                                source.local(),
                                place.local()
                            ));
                            return;
                        }
                    }

                    let load_reg = self.next_reg;

                    self.next_reg += 1;

                    // Load the source with its OWN slot type. The destination
                    // width is not the storage width of the source: e.g. an
                    // `عدد32` call result lives in an `i32` slot, and assigning
                    // it to an `عدد` local must not emit `load i64, i64*` from
                    // that `i32` alloca. Convert explicitly after the load.
                    let source_type = self.operand_to_type(operand);

                    self.ir_lines.push(format!(
                        "  {} = load {}, {}* {}",
                        format!("%{}", load_reg),
                        source_type,
                        source_type,
                        src
                    ));

                    let load_reg = if source_type == place_type {
                        load_reg
                    } else if source_type.ends_with('*') && place_type.ends_with('*') {
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = bitcast {} %{} to {}",
                            cast_reg, source_type, load_reg, place_type
                        ));
                        cast_reg
                    } else if source_type.ends_with('*') && is_integer_ir_type(&place_type) {
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = ptrtoint {} %{} to {}",
                            cast_reg, source_type, load_reg, place_type
                        ));
                        cast_reg
                    } else if is_integer_ir_type(&source_type) && place_type.ends_with('*') {
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = inttoptr {} %{} to {}",
                            cast_reg, source_type, load_reg, place_type
                        ));
                        cast_reg
                    } else if let (Some(from), Some(to)) = (
                        integer_ir_width(&source_type),
                        integer_ir_width(&place_type),
                    ) {
                        let op = if to < from {
                            "trunc"
                        } else if from <= 8 {
                            "zext"
                        } else {
                            "sext"
                        };
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = {} {} %{} to {}",
                            cast_reg, op, source_type, load_reg, place_type
                        ));
                        cast_reg
                    } else if is_integer_ir_type(&source_type) && place_type == "double" {
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        let op = if source_type == "i8" {
                            "uitofp"
                        } else {
                            "sitofp"
                        };
                        self.ir_lines.push(format!(
                            "  %{} = {} {} %{} to double",
                            cast_reg, op, source_type, load_reg
                        ));
                        cast_reg
                    } else if source_type == "double" && is_integer_ir_type(&place_type) {
                        let cast_reg = self.next_reg;
                        self.next_reg += 1;
                        let op = if place_type == "i8" {
                            "fptoui"
                        } else {
                            "fptosi"
                        };
                        self.ir_lines.push(format!(
                            "  %{} = {} double %{} to {}",
                            cast_reg, op, load_reg, place_type
                        ));
                        cast_reg
                    } else {
                        self.backend_error = Some(format!(
                            "unsupported MIR assignment cast from {} to {}",
                            source_type, place_type
                        ));
                        return;
                    };

                    // A whole parameter (or any borrowed place) is CALLER
                    // memory. Copying a string out of it must duplicate:
                    // the caller still owns and drops the original.
                    let borrowed_string = source_place
                        .as_ref()
                        .map_or(false, |p| self.borrowed_string_place(p));
                    let stored_reg = if borrowed_string {
                        let dup_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = call i8* @shahin_strdup(i8* %{})",
                            dup_reg, load_reg
                        ));
                        dup_reg
                    } else {
                        load_reg
                    };

                    self.ir_lines.push(format!(
                        "  store {} %{}, {}* {}",
                        place_type, stored_reg, place_type, dest
                    ));

                    // A borrowed aggregate's owned strings must be duplicated
                    // in the destination too; the source (the caller's value)
                    // must NOT be nulled, because the caller still drops it.
                    if let Some(shahin_ty) = source_place
                        .as_ref()
                        .and_then(|p| self.borrowed_owned_aggregate(p))
                    {
                        // Arrays / enums / optionals inside the aggregate own
                        // heap data the backend cannot duplicate. Copying the
                        // borrowed value by shallow alias would leave the
                        // callee's scope drop and the caller's drop releasing
                        // one allocation (measured: STATUS_HEAP_CORRUPTION
                        // 0xc0000374). Fail closed until a deep copy exists.
                        if self.has_noncloneable_owned_leaf(&shahin_ty) {
                            let root = source_place.as_ref().map(|p| p.local()).unwrap_or_default();
                            self.backend_error = Some(format!(
                                "cannot copy caller-owned parameter local {}: its aggregate \
                                 contains an owned value with no deep-copy implementation \
                                 (array/enum/optional)",
                                root
                            ));
                            return;
                        }
                        let mut dest_indices = vec![0];
                        self.clone_owned_strings_in_place(
                            &dest,
                            &place_type,
                            &shahin_ty,
                            &mut dest_indices,
                        );
                    } else if let Some(place) = move_place {
                        if !self.place_root_is_parameter(&place) {
                            self.null_moved_place(&place);
                        }
                    } else if let Operand::Copy(_, p) = operand {
                        if p.projection().is_empty() {
                            if let Some(shahin_ty) =
                                self.local_shahin_types.get(&p.local()).cloned()
                            {
                                if matches!(shahin_ty, ShahinType::Struct(_, _))
                                    && self.type_needs_null(&shahin_ty)
                                {
                                    // Copy of a struct that owns strings: the

                                    // load/store above is a shallow alias.

                                    // Deep-copy the owned strings so source and

                                    // destination can be dropped independently

                                    // (no double-free, and the source stays

                                    // usable for later reads).

                                    let mut dest_indices = vec![0];

                                    self.clone_owned_strings_in_place(
                                        &dest,
                                        &place_type,
                                        &shahin_ty,
                                        &mut dest_indices,
                                    );

                                    let mut src_indices = vec![0];

                                    self.null_noncloneable_owned_fields(
                                        p.local(),
                                        &place_type,
                                        &shahin_ty,
                                        &mut src_indices,
                                    );
                                }
                            }
                        }
                    }
                }
            }

            Rvalue::Borrow(_, _kind, place) => {
                // Borrow the exact MIR place; projected fields use a GEP address.

                // We need to store this ADDRESS (not the VALUE) to dest

                let (source_ptr, src_type) = if place.projection().is_empty() {
                    let src_local = place.local();
                    let src_type = self
                        .local_types
                        .get(&src_local)
                        .cloned()
                        .unwrap_or_else(|| "i64".to_string());
                    (format!("%{}", src_local), src_type)
                } else if let Some(address) = self.emit_element_address(place) {
                    address
                } else {
                    let Some(address) = self.emit_field_address(place) else {
                        self.backend_error = Some(format!(
                            "unsupported borrow place projection {:?} on local {}",
                            place.projection(),
                            place.local()
                        ));
                        return;
                    };
                    address
                };

                let ptr_reg = self.next_reg;

                self.next_reg += 1;

                // The reference VALUE is the address of the referent, i.e. a
                // `src_type*`. The destination slot holds that value, so its
                // type must be exactly one pointer level above `src_type`.
                // `strip_suffix('*')` removes ONE level: `trim_end_matches('*')`
                // strips every trailing star and turned `i8**` into `i8`,
                // emitting `store i8` into an `i8**` slot (B3).
                let slot_pointee = place_type.strip_suffix('*');

                if slot_pointee == Some(src_type.as_str()) {
                    // Proper pointer slot: store the address directly, with no
                    // integer round-trip and exactly one definition per value.
                    self.ir_lines.push(format!(
                        "  store {}* {}, {}** {}",
                        src_type, source_ptr, src_type, dest
                    ));
                } else if place_type == "i64" {
                    // Integer word representation of a reference (legacy
                    // carriers). The address is materialised once.
                    self.ir_lines.push(format!(
                        "  %{} = ptrtoint {}* {} to i64",
                        ptr_reg, src_type, source_ptr
                    ));
                    self.ir_lines
                        .push(format!("  store i64 %{}, i64* {}", ptr_reg, dest));
                } else if place_type == src_type && src_type.ends_with('*') {
                    // Reborrow of a reference-typed place (`تطلع(تي)` with
                    // `تي: &متحرك ت` against `ت: &ت`, lowered as a borrow of the
                    // reference local itself): the borrow value IS the pointer
                    // already stored in that local, so copy it instead of
                    // taking the address of the local. The Gate's promised
                    // BorrowData row stays materialized.
                    let ref_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = load {}, {}* {}",
                        ref_reg, src_type, src_type, source_ptr
                    ));
                    self.ir_lines.push(format!(
                        "  store {} %{}, {}* {}",
                        src_type, ref_reg, place_type, dest
                    ));
                } else {
                    // Any other slot type cannot hold a pointer without
                    // truncation or a type-confused store. Fail closed instead
                    // of emitting invalid LLVM IR.
                    self.backend_error = Some(format!(
                        "unsupported reference representation: source {} (address {}) to destination slot {} (place {:?})",
                        src_type, format!("{}*", src_type), place_type, place
                    ));
                    return;
                }
            }

            Rvalue::BinaryOp(_, op, lhs, rhs) => {
                let lhs_val = self.operand_to_string(lhs);

                let rhs_val = self.operand_to_string(rhs);

                let op_str = self.binary_op_to_string(op);

                let mut lhs_type = self.operand_to_type(lhs);

                let mut rhs_type = self.operand_to_type(rhs);

                // Special case: string concatenation via shahin_string_concat

                if *op == BinaryOp::Add && lhs_type == "i8*" && rhs_type == "i8*" {
                    let dest = self.place_to_string(place);

                    let dest_type = self
                        .local_types
                        .get(&place.local())
                        .cloned()
                        .unwrap_or_else(|| "i8*".to_string());

                    // Load from allocas if needed

                    let mut lhs_loaded = lhs_val.clone();

                    let mut rhs_loaded = rhs_val.clone();

                    // Only a bare local place is an alloca slot whose value must
                    // be loaded. Constants and projected operands are already
                    // materialized to an `i8*` value by `operand_to_string`;
                    // loading their `%N` register again dereferences a string
                    // pointer as `i8**` (AO-P2-S2-TEXT-DEFECT-01).
                    let lhs_is_local = matches!(
                        lhs,
                        Operand::Copy(_, place) | Operand::Move(_, place)
                            if place.projection().is_empty()
                    );

                    let rhs_is_local = matches!(
                        rhs,
                        Operand::Copy(_, place) | Operand::Move(_, place)
                            if place.projection().is_empty()
                    );

                    if lhs_is_local {
                        let load_reg = format!("%{}", self.next_reg);

                        self.next_reg += 1;

                        self.ir_lines.push(format!(
                            "  {} = load {}, {}* {}",
                            load_reg, lhs_type, lhs_type, lhs_val
                        ));

                        lhs_loaded = load_reg;
                    }

                    if rhs_is_local {
                        let load_reg = format!("%{}", self.next_reg);

                        self.next_reg += 1;

                        self.ir_lines.push(format!(
                            "  {} = load {}, {}* {}",
                            load_reg, rhs_type, rhs_type, rhs_val
                        ));

                        rhs_loaded = load_reg;
                    }

                    let lhs_i8ptr = self.ensure_i8ptr(&lhs_loaded, &lhs_type);

                    let rhs_i8ptr = self.ensure_i8ptr(&rhs_loaded, &rhs_type);

                    let concat_reg = format!("%{}", self.next_reg);

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  {} = call i8* @shahin_string_concat(i8* {}, i8* {})",
                        concat_reg, lhs_i8ptr, rhs_i8ptr
                    ));

                    self.ir_lines.push(format!(
                        "  store i8* {}, {}* {}",
                        concat_reg, dest_type, dest
                    ));

                    if let Operand::Move(_, move_place) = lhs {
                        self.null_moved_place(move_place);
                    }

                    if let Operand::Move(_, move_place) = rhs {
                        self.null_moved_place(move_place);
                    }

                    return;
                }

                // Determine the result type - comparison operations return i1

                let is_comparison = matches!(
                    op,
                    BinaryOp::Eq
                        | BinaryOp::Ne
                        | BinaryOp::Lt
                        | BinaryOp::Le
                        | BinaryOp::Gt
                        | BinaryOp::Ge
                );

                // #53 (CODEGEN-LLC-OR-ARITY): for `and`/`or` the operand type is
                // the COMMON domain of both sides, not the left side's. The MIR
                // arrives with `(h == 32)` materialised in an `i64` slot and the
                // second comparison in an `i1` temp, so using `lhs_type` emitted
                // `or i64 %a, %b` with `%b: i1` (llc: `'%b' defined with type
                // 'i1' but expected 'i64'`). `i1` wins only when BOTH sides are
                // already boolean; otherwise the wide side decides and the `i1`
                // operand is zero-extended below.
                let is_boolean_logic = matches!(op, BinaryOp::And | BinaryOp::Or | BinaryOp::Xor);
                let mut result_type = if is_comparison {
                    "i1".to_string()
                } else if is_boolean_logic && lhs_type == "i1" && rhs_type == "i1" {
                    "i1".to_string()
                } else {
                    lhs_type.clone()
                };

                // Check if operands are local registers that need loading

                // Local registers are allocas and need to be loaded

                let lhs_is_local = lhs_val.starts_with('%')
                    && !lhs_val.contains(".")
                    && lhs_val[1..].chars().all(|c| c.is_ascii_digit());

                let rhs_is_local = rhs_val.starts_with('%')
                    && !rhs_val.contains(".")
                    && rhs_val[1..].chars().all(|c| c.is_ascii_digit());

                let (final_lhs, final_rhs, final_type) = if lhs_is_local || rhs_is_local {
                    let mut lhs_loaded = lhs_val.clone();

                    let mut rhs_loaded = rhs_val.clone();

                    let mut op_type = lhs_type.clone();

                    if lhs_is_local {
                        let load_reg = format!("%{}", self.next_reg);

                        self.next_reg += 1;

                        self.ir_lines.push(format!(
                            "  {} = load {}, {}* {}",
                            load_reg, lhs_type, lhs_type, lhs_val
                        ));

                        lhs_loaded = load_reg;
                    }

                    if rhs_is_local {
                        let load_reg = format!("%{}", self.next_reg);

                        self.next_reg += 1;

                        self.ir_lines.push(format!(
                            "  {} = load {}, {}* {}",
                            load_reg, rhs_type, rhs_type, rhs_val
                        ));

                        rhs_loaded = load_reg;
                    }

                    // #53: a boolean domain meeting a wide domain must be widened
                    // on BOTH sides (`i1 -> i64`), for every operator that folds
                    // them: comparisons already avoided the mix, `and`/`or`/`xor`
                    // did not.
                    if is_boolean_logic && lhs_type != rhs_type {
                        let wide = if lhs_type == "i1" {
                            rhs_type.clone()
                        } else {
                            lhs_type.clone()
                        };
                        if lhs_type == "i1" && wide == "i64" {
                            let cast_reg = format!("%{}", self.next_reg);
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  {} = zext i1 {} to i64", cast_reg, lhs_loaded));
                            lhs_loaded = cast_reg;
                            lhs_type = "i64".to_string();
                            op_type = "i64".to_string();
                            result_type = "i64".to_string();
                        } else if rhs_type == "i1" && wide == "i64" {
                            let cast_reg = format!("%{}", self.next_reg);
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  {} = zext i1 {} to i64", cast_reg, rhs_loaded));
                            rhs_loaded = cast_reg;
                            rhs_type = "i64".to_string();
                            op_type = "i64".to_string();
                            result_type = "i64".to_string();
                        }
                    }

                    // Promote mismatched integer widths to the WIDER type,
                    // signed. Previously only the `i32`/`i64` pair matched,
                    // and it widened with `zext`, so `-1` (عدد32) compared as
                    // 4294967295 against an `عدد`, and `عدد32 + عدد64`
                    // emitted `add i32 %a, %b` with an `i64` operand — an
                    // invalid module that llc refused ("defined with type
                    // 'i64' but expected 'i32'").
                    if lhs_type != rhs_type {
                        if let (Some(lw), Some(rw)) =
                            (integer_ir_width(&lhs_type), integer_ir_width(&rhs_type))
                        {
                            if lw != rw {
                                let (narrow_ty, narrow_val, wide_ty, narrow_is_lhs) = if lw < rw {
                                    (lhs_type.clone(), lhs_loaded.clone(), rhs_type.clone(), true)
                                } else {
                                    (
                                        rhs_type.clone(),
                                        rhs_loaded.clone(),
                                        lhs_type.clone(),
                                        false,
                                    )
                                };
                                let cast_reg = format!("%{}", self.next_reg);
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  {} = {} {} {} to {}",
                                    cast_reg,
                                    integer_widen_op(&narrow_ty),
                                    narrow_ty,
                                    narrow_val,
                                    wide_ty
                                ));
                                if narrow_is_lhs {
                                    lhs_loaded = cast_reg;
                                } else {
                                    rhs_loaded = cast_reg;
                                }
                                op_type = wide_ty.clone();
                                if !is_comparison {
                                    result_type = wide_ty;
                                }
                            }
                        }
                    }

                    // Handle pointer arithmetic: convert char* to i64 for arithmetic ops

                    // Only for subtraction/addition, not comparisons

                    if !is_comparison && (lhs_type == "i8*" || rhs_type == "i8*") {
                        if lhs_type == "i8*" {
                            let lhs_i8ptr = self.ensure_i8ptr(&lhs_loaded, &lhs_type);

                            let cast_reg = format!("%{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  {} = ptrtoint i8* {} to i64",
                                cast_reg, lhs_i8ptr
                            ));

                            lhs_loaded = cast_reg;

                            op_type = "i64".to_string();

                            result_type = "i64".to_string();
                        }

                        if rhs_type == "i8*" {
                            let rhs_i8ptr = self.ensure_i8ptr(&rhs_loaded, &rhs_type);

                            let cast_reg = format!("%{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  {} = ptrtoint i8* {} to i64",
                                cast_reg, rhs_i8ptr
                            ));

                            rhs_loaded = cast_reg;

                            op_type = "i64".to_string();

                            result_type = "i64".to_string();
                        }
                    }

                    (lhs_loaded, rhs_loaded, op_type)
                } else {
                    (lhs_val, rhs_val, lhs_type.clone())
                };

                // AO-POST-AUDIT-02 O-2: guard shifts so LLVM never evaluates an
                // out-of-range shift amount. The valid range for the 64-bit
                // signed representation is [0, 63]; a dynamic out-of-range
                // amount traps before the shift instruction executes.

                if matches!(op, BinaryOp::Shl | BinaryOp::Shr) {
                    self.emit_shift_amount_guard(&final_rhs, &final_type);
                }

                // Use next_reg for the result to avoid conflicts with allocas

                let result_reg = format!("%{}", self.next_reg);

                self.next_reg += 1;

                // Use the operand type for the icmp, not the result type

                self.ir_lines.push(format!(
                    "  {} = {} {} {}, {}",
                    result_reg, op_str, final_type, final_lhs, final_rhs
                ));

                // Get the destination type for storing

                let dest_type = self
                    .local_types
                    .get(&place.local())
                    .cloned()
                    .unwrap_or_else(|| "i64".to_string());

                // If result type differs from destination type, zero-extend or cast

                let final_result = if result_type != dest_type {
                    let cast_reg = format!("%{}", self.next_reg);

                    self.next_reg += 1;

                    if (result_type == "i64" || result_type == "i32") && dest_type == "i8*" {
                        self.ir_lines.push(format!(
                            "  {} = inttoptr {} {} to {}",
                            cast_reg, result_type, result_reg, dest_type
                        ));
                    } else if result_type == "i8*" && (dest_type == "i64" || dest_type == "i32") {
                        self.ir_lines.push(format!(
                            "  {} = ptrtoint {} {} to {}",
                            cast_reg, result_type, result_reg, dest_type
                        ));
                    } else if let (Some(from), Some(to)) =
                        (integer_ir_width(&result_type), integer_ir_width(&dest_type))
                    {
                        // The arithmetic result keeps its operand width; the
                        // destination slot decides the conversion. `zext` here
                        // lost the sign of every negative `عدد32` expression
                        // stored into an `عدد`.
                        let op = if to < from {
                            "trunc"
                        } else {
                            integer_widen_op(&result_type)
                        };
                        self.ir_lines.push(format!(
                            "  {} = {} {} {} to {}",
                            cast_reg, op, result_type, result_reg, dest_type
                        ));
                    } else {
                        self.ir_lines.push(format!(
                            "  {} = zext {} {} to {}",
                            cast_reg, result_type, result_reg, dest_type
                        ));
                    }

                    cast_reg
                } else {
                    result_reg
                };

                // Store the result to the destination place

                self.ir_lines.push(format!(
                    "  store {} {}, {}* {}",
                    dest_type, final_result, dest_type, dest
                ));
            }

            Rvalue::UnaryOp(_, op, operand) => {
                let val_str = self.operand_to_string(operand);

                let op_type = self.operand_to_type(operand);

                let is_local = val_str.starts_with('%')
                    && !val_str.contains(".")
                    && val_str[1..].chars().all(|c| c.is_ascii_digit());

                let loaded_val = if is_local {
                    let load_reg = format!("%{}", self.next_reg);

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  {} = load {}, {}* {}",
                        load_reg, op_type, op_type, val_str
                    ));

                    load_reg
                } else {
                    val_str
                };

                let result_reg = format!("%{}", self.next_reg);

                self.next_reg += 1;

                match op {
                    UnaryOp::Not => {
                        if op_type == "i1" {
                            self.ir_lines
                                .push(format!("  {} = xor i1 {}, 1", result_reg, loaded_val));
                        } else {
                            self.ir_lines.push(format!(
                                "  {} = xor {} {}, -1",
                                result_reg, op_type, loaded_val
                            ));
                        }
                    }

                    UnaryOp::Neg => {
                        self.ir_lines.push(format!(
                            "  {} = sub {} 0, {}",
                            result_reg, op_type, loaded_val
                        ));
                    }
                }

                let dest_type = self
                    .local_types
                    .get(&place.local())
                    .cloned()
                    .unwrap_or_else(|| "i64".to_string());

                // A unary result of a different integer width must be
                // converted with `trunc`/`sext`: `zext i32` reported the
                // negation of 5 as 4294967291 in an `عدد` slot.
                let store_val = if op_type != dest_type {
                    match (integer_ir_width(&op_type), integer_ir_width(&dest_type)) {
                        (Some(from), Some(to)) if from != to => {
                            let op = if to < from {
                                "trunc"
                            } else {
                                integer_widen_op(&op_type)
                            };
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = {} {} {} to {}",
                                cast_reg, op, op_type, result_reg, dest_type
                            ));
                            format!("%{}", cast_reg)
                        }
                        _ => result_reg.clone(),
                    }
                } else {
                    result_reg.clone()
                };

                self.ir_lines.push(format!(
                    "  store {} {}, {}* {}",
                    dest_type, store_val, dest_type, dest
                ));
            }

            Rvalue::Cast(_, operand, target_ty) => {
                let val = self.operand_to_string(operand);

                // Source representation: the operand's own type. Destination: the
                // annotation the carrier recorded for this cast, falling back to
                // the destination local's type (legacy `Cast` carries a sentinel).
                // The SOURCE representation of a conversion is the operand's OWN
                // type. `operand_to_type` describes the storage the operand
                // would be read into, which for a local is the codegen-assigned
                // SLOT type and can already be the destination (`i32`). Using it
                // made every equal-width conversion disappear (a pointer cast
                // silently became an `i32` store) — the operand slot is not the
                // source type.
                let op_type = match operand {
                    Operand::Constant(_, Constant::Int(_)) => "i64".to_string(),
                    Operand::Constant(_, Constant::Float(_)) => "double".to_string(),
                    Operand::Constant(_, Constant::Bool(_)) => "i1".to_string(),
                    Operand::Constant(_, Constant::Char(_)) => "i64".to_string(),
                    Operand::Constant(_, Constant::String(_)) => "i8*".to_string(),
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => self
                        .resolve_shahin_type(*ty)
                        .map(|st| self.shahin_type_to_ir(&st))
                        .unwrap_or_else(|| self.operand_to_type(operand)),
                };

                let is_local = val.starts_with('%')
                    && !val.contains(".")
                    && val[1..].chars().all(|c| c.is_ascii_digit());

                let loaded_val = if is_local {
                    let load_reg = format!("%{}", self.next_reg);

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  {} = load {}, {}* {}",
                        load_reg, op_type, op_type, val
                    ));

                    load_reg
                } else {
                    val
                };

                let annotated = self
                    .resolve_shahin_type(*target_ty)
                    .map(|ty| self.shahin_type_to_ir(&ty));
                let dest_type = match annotated {
                    Some(ty) if ty != "void" => ty,
                    _ => self
                        .local_types
                        .get(&place.local())
                        .cloned()
                        .unwrap_or_else(|| "i64".to_string()),
                };
                // The value is stored through the cast's own type so the
                // assignment keeps its annotated destination representation.
                // The slot type must move WITH it: a later read of this local
                // is typed from the slot, and a stale slot type would turn the
                // converted value back into the source representation.
                if self.local_types.get(&place.local()) != Some(&dest_type) {
                    self.local_types.insert(place.local(), dest_type.clone());
                }
                if let Some(st) = self.resolve_shahin_type(*target_ty) {
                    if self.shahin_type_to_ir(&st) == dest_type {
                        self.local_shahin_types.insert(place.local(), st);
                    }
                }

                let result = if op_type == dest_type {
                    loaded_val
                } else {
                    let opcode = if op_type.ends_with('*') && dest_type.ends_with('*') {
                        Some("bitcast")
                    } else if op_type.ends_with('*') && is_integer_ir_type(&dest_type) {
                        Some("ptrtoint")
                    } else if is_integer_ir_type(&op_type) && dest_type.ends_with('*') {
                        Some("inttoptr")
                    } else if is_integer_ir_type(&op_type) && is_integer_ir_type(&dest_type) {
                        match (integer_ir_width(&op_type), integer_ir_width(&dest_type)) {
                            (Some(src), Some(dst)) if src < dst => {
                                Some(if op_type == "i1" || op_type == "i8" {
                                    "zext"
                                } else {
                                    "sext"
                                })
                            }
                            (Some(src), Some(dst)) if src > dst => Some("trunc"),
                            _ => None,
                        }
                    } else if is_integer_ir_type(&op_type) && dest_type == "double" {
                        Some(if op_type == "i8" { "uitofp" } else { "sitofp" })
                    } else if op_type == "double" && is_integer_ir_type(&dest_type) {
                        Some(if dest_type == "i8" {
                            "fptoui"
                        } else {
                            "fptosi"
                        })
                    } else {
                        None
                    };

                    if let Some(opcode) = opcode {
                        let result_reg = format!("%{}", self.next_reg);
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  {} = {} {} {} to {}",
                            result_reg, opcode, op_type, loaded_val, dest_type
                        ));
                        result_reg
                    } else {
                        self.backend_error = Some(format!(
                            "unsupported MIR cast from {} to {}",
                            op_type, dest_type
                        ));
                        return;
                    }
                };

                self.ir_lines.push(format!(
                    "  store {} {}, {}* {}",
                    dest_type, result, dest_type, dest
                ));
            }

            Rvalue::Dereference(_, src_place) => {
                // For `*reference`, load the stored address and copy the referent.
                if src_place.projection().is_empty() {
                    let src_local = src_place.local();
                    let ref_type = self
                        .local_types
                        .get(&src_local)
                        .cloned()
                        .unwrap_or_else(|| "i64".to_string());
                    let shahin_ty = self.local_shahin_types.get(&src_local).cloned();
                    let pointee_shahin: Option<ShahinType> = match &shahin_ty {
                        Some(ShahinType::Ref(inner, _)) | Some(ShahinType::Pointer(inner)) => {
                            Some((**inner).clone())
                        }
                        _ => None,
                    };
                    // The pointee belongs to the caller (or to foreign memory).
                    // An owned leaf the backend cannot duplicate would make the
                    // destination the second owner of caller memory; refuse
                    // instead of emitting the double release.
                    if let Some(pointee) = &pointee_shahin {
                        if self.type_needs_null(pointee)
                            && self.has_noncloneable_owned_leaf(pointee)
                        {
                            self.backend_error = Some(format!(
                                "cannot copy pointee of local {}: it owns an array/enum/optional \
                                 value with no deep-copy implementation",
                                src_local
                            ));
                            return;
                        }
                    }
                    let pointee_ty = pointee_shahin.as_ref().map(|ty| self.shahin_type_to_ir(ty));
                    // Only a pointer whose pointee cannot be named is a
                    // representation we must refuse. A local with NO semantic
                    // type at all (legacy host) keeps the legacy behavior: the
                    // destination of the dereference already carries the load
                    // width, so `*p` still reads through the pointer.
                    let pointee_ty = match pointee_ty {
                        Some(ty) => ty,
                        None if shahin_ty.is_none() => place_type.clone(),
                        None => {
                            self.backend_error = Some(format!(
                                "cannot resolve pointee type for dereference of local {}",
                                src_local
                            ));
                            return;
                        }
                    };
                    let ref_ir_type = shahin_ty
                        .as_ref()
                        .map(|ty| self.shahin_type_to_ir(ty))
                        .unwrap_or_default();
                    let representation_ok = shahin_ty.is_none()
                        || pointee_ty == place_type
                        || ref_type == "i64"
                        || ref_type == ref_ir_type;
                    if !representation_ok {
                        self.backend_error = Some(format!(
                            "unsupported dereference representation: reference {}, pointee {}, destination {}",
                            ref_type, pointee_ty, place_type
                        ));
                        return;
                    }
                    let load_reg = self.next_reg;
                    self.next_reg += 1;
                    if ref_type == "i64" {
                        self.ir_lines
                            .push(format!("  %{} = load i64, i64* %{}", load_reg, src_local));
                    } else {
                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* %{}",
                            load_reg, ref_type, ref_type, src_local
                        ));
                    }
                    let ptr_operand = if ref_type == "i64" {
                        let ptr_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = inttoptr i64 %{} to {}*",
                            ptr_reg, load_reg, place_type
                        ));
                        format!("%{}", ptr_reg)
                    } else {
                        format!("%{}", load_reg)
                    };
                    let value_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = load {}, {}* {}",
                        value_reg, place_type, place_type, ptr_operand
                    ));
                    let dest = self.place_to_string(place);
                    self.ir_lines.push(format!(
                        "  store {} %{}, {}* {}",
                        place_type, value_reg, place_type, dest
                    ));
                    // The pointee is CALLER (or foreign) memory, so the load
                    // above is a shallow alias. An owned destination would free
                    // the caller's leaves through its scope drop; give it its
                    // own duplicates, the same non-destructive rule a field read
                    // uses. Measured before this rule: a callee that only READ
                    // a `&صندوق`'s string field crashed at teardown
                    // (STATUS_HEAP_CORRUPTION 0xc0000374 in
                    // `probe_ref_read_only`).
                    if let Some(pointee) = &pointee_shahin {
                        if matches!(pointee, ShahinType::Str | ShahinType::Struct(_, _))
                            && self.type_needs_null(pointee)
                        {
                            let mut dest_indices = vec![0];
                            self.clone_owned_strings_in_place(
                                &dest,
                                &place_type,
                                pointee,
                                &mut dest_indices,
                            );
                        }
                    }
                    return;
                }
                self.backend_error = Some(format!(
                    "unsupported projected dereference source {:?}",
                    src_place.projection()
                ));
                return;
            }

            Rvalue::FieldAccess {
                result_ty,

                object,

                field,

                struct_type,
            } => {
                // Generate field access: getelementptr then load then store

                let obj_str = self.operand_to_ptr_string(object);

                // AO-STRUCT-LAYOUT-01: the aggregate, the slot and the field type
                // come from ONE authority (`user_struct_layout`), so they cannot
                // disagree the way `{ i32 }` and slot 0 disagreed with the
                // `{ i64, i64 }` alloca they were addressing.
                //
                // The object's own TypeId leads. When the MIR recorded only the
                // arena's `Unknown` placeholder for it — measured on the
                // `متغير ن = نقطة { س: 10, ص: 20 }` shape, where `ن`'s local was
                // declared `Unknown` and `struct_type` arrived as the empty
                // string — the type primed for the object's local is the next
                // authority the backend holds. When none of them can answer,
                // codegen stops with a diagnostic instead of guessing: the old
                // default printed the LAST field for any read and exited 0.
                let operand_type_id = match object {
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => Some(*ty),
                    Operand::Constant(_, _) => None,
                };
                let object_fields = self.operand_local_struct_fields(object);

                let struct_ir_type = match self.resolve_aggregate_ir_type(
                    struct_type,
                    operand_type_id,
                    object_fields.clone(),
                ) {
                    Ok(ir) => ir,
                    Err(diagnostic) => {
                        self.backend_error = Some(diagnostic);
                        return;
                    }
                };

                let resolved = match self.resolve_field_shape(
                    struct_type,
                    field,
                    operand_type_id,
                    object_fields,
                ) {
                    Ok(shape) => shape,
                    Err(diagnostic) => {
                        self.backend_error = Some(diagnostic);
                        return;
                    }
                };

                // A field read through a reference must address the pointee, not
                // the stack slot that stores the pointer. Reuse the backend's typed
                // field-address routine without materializing a copy of the aggregate.
                let reference_local = match object {
                    Operand::Copy(_, place) | Operand::Move(_, place)
                        if place.projection().is_empty() =>
                    {
                        self.local_shahin_types.get(&place.local()).and_then(|ty| {
                            matches!(ty, ShahinType::Ref(_, _) | ShahinType::Pointer(_))
                                .then_some(place.local())
                        })
                    }
                    _ => None,
                };

                let (field_ptr, field_ir_type) = if let Some(local) = reference_local {
                    let field_place = Place::local_only(local).field(resolved.slot as u32);
                    let Some((address, address_ty)) = self.emit_field_address(&field_place) else {
                        self.backend_error = Some(format!(
                            "[SH-IR-REF-FIELD] cannot address field {:?} through reference local {}",
                            field, local
                        ));
                        return;
                    };
                    if address_ty != resolved.ir_type {
                        self.backend_error = Some(format!(
                            "[SH-IR-REF-FIELD] field type disagreement for {:?}: layout={}, reference projection={}",
                            field, resolved.ir_type, address_ty
                        ));
                        return;
                    }
                    (address, address_ty)
                } else {
                    let gep_index_tokens: Vec<String> = resolved
                        .gep_indices
                        .iter()
                        .map(|idx| format!("i32 {}", idx))
                        .collect();
                    let base_ptr = obj_str.clone();
                    let ptr_reg = self.next_reg;
                    self.next_reg += 1;
                    let gep_suffix = gep_index_tokens.join(", ");
                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* {}, i32 0, {}",
                        ptr_reg, struct_ir_type, struct_ir_type, base_ptr, gep_suffix
                    ));
                    (format!("%{}", ptr_reg), resolved.ir_type.clone())
                };

                // Load the field from the exact address resolved above.
                let load_reg = self.next_reg;
                self.next_reg += 1;
                self.ir_lines.push(format!(
                    "  %{} = load {}, {}* {}",
                    load_reg, field_ir_type, field_ir_type, field_ptr
                ));

                // AO-FIELDTY-WIDTH (e19): honour the MIR-declared `result_ty`.
                // The struct field may be *narrower* than the destination place
                // — notably the builtin Option/Result tag is `i1` while the
                // match-discriminant local produced by `lower_match_pattern` is
                // an `i64` temp. Storing the raw field width (`store i1`) into a
                // wider slot, then reading it back with `load i64` at the
                // `SwitchInt`, leaves the high bytes uninitialised → the match
                // branches on stack garbage (works on Windows only because its
                // stack happens to be zeroed). Zero-extend so the stored value
                // occupies the full destination width. Restricted to
                // scalar-integer widening so pointer / aggregate fields are
                // byte-identical to before.
                let dest_ir_type = self.mir_type_to_ir(*result_ty);

                let int_width = |t: &str| -> Option<u32> {
                    let b = t.strip_prefix('i')?;
                    if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) {
                        b.parse::<u32>().ok()
                    } else {
                        None
                    }
                };

                let (store_ty, store_reg) =
                    match (int_width(&field_ir_type), int_width(&dest_ir_type)) {
                        (Some(fw), Some(dw)) if dw > fw => {
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = zext {} %{} to {}",
                                cast_reg, field_ir_type, load_reg, dest_ir_type
                            ));
                            (dest_ir_type, cast_reg)
                        }
                        _ => (field_ir_type.clone(), load_reg),
                    };

                // Store to the destination place

                self.ir_lines.push(format!(
                    "  store {} %{}, {}* {}",
                    store_ty, store_reg, store_ty, dest
                ));

                // The field's semantic type comes from the same resolution that
                // chose its slot, so the ownership bookkeeping below (deep clone,
                // null-on-move) walks the layout the GEP just addressed.
                if let Some(field_shahin_type) = resolved.shahin_type.clone() {
                    if self.type_needs_null(&field_shahin_type) {
                        // Reading an owned field out of caller memory (a
                        // by-value parameter or a reference parameter) is a
                        // borrow, never a transfer: the caller still destroys
                        // what the field names. A `نص` is duplicated into the
                        // result (see the `Str` arm below). Every other owning
                        // field type has no deep copy, so the result is a
                        // borrowed view: the source is NOT nulled and the
                        // result local is never dropped.
                        let object_place = match object {
                            Operand::Copy(_, p) | Operand::Move(_, p) => Some(p),
                            Operand::Constant(_, _) => None,
                        };
                        let caller_owned =
                            object_place.map_or(false, |p| self.place_root_is_parameter(p));
                        // Caller memory is never owned (continuations 22–23),
                        // even now that arrays have a deep copy: the callee must
                        // not allocate-and-free a private clone merely to read
                        // one element of a borrowed field. A cloneable string
                        // leaf is still duplicated below (the continuation
                        // 20/21 contract); every other owning leaf stays a
                        // borrowed view whose local is never dropped.
                        if caller_owned && self.has_noncloneable_owned_leaf(&field_shahin_type) {
                            self.caller_borrow_locals.insert(place.local());
                        } else if self.type_deep_cloneable(&field_shahin_type) {
                            // Non-destructive read: duplicate the whole owned
                            // payload into the destination and leave the source
                            // untouched. Covers `نص` (strdup), structs (field by
                            // field) and arrays (element by element). The source
                            // stays readable and its scope-exit drop frees its
                            // own copy, so both owners release distinct memory.
                            let mut dest_indices = vec![0];
                            self.emit_clone_owned_value(
                                &dest,
                                &field_ir_type,
                                &field_shahin_type,
                                &mut dest_indices,
                            );
                        } else {
                            match &field_shahin_type {
                                ShahinType::Str => {
                                    // Non-destructive read: the result owns a fresh

                                    // heap copy (strdup is NULL-safe) and the source

                                    // struct stays readable for later uses (the

                                    // self-host lexer re-reads س.المدخل and

                                    // ن.الحالة.المدخل while keeping the struct alive).

                                    let dup_reg = self.next_reg;

                                    self.next_reg += 1;

                                    self.ir_lines.push(format!(
                                        "  %{} = call i8* @shahin_strdup(i8* %{})",
                                        dup_reg, load_reg
                                    ));

                                    self.ir_lines.push(format!(
                                        "  store i8* %{}, {}* {}",
                                        dup_reg, field_ir_type, dest
                                    ));
                                }

                                ShahinType::Struct(_, _) => {
                                    if let Operand::Copy(_, place) | Operand::Move(_, place) =
                                        object
                                    {
                                        // The shallow copy at `dest` shares owned

                                        // substrings with the source; deep-copy them

                                        // into `dest` so both can be dropped

                                        // independently, and transfer non-cloneable

                                        // owned subfields (arrays/enums/...) to the

                                        // result by nulling them in the source.

                                        let mut dest_indices = vec![0];

                                        self.clone_owned_strings_in_place(
                                            &dest,
                                            &field_ir_type,
                                            &field_shahin_type,
                                            &mut dest_indices,
                                        );

                                        // AO-STRUCT-LAYOUT-01: the chain the GEP
                                        // used is the chain the source field is
                                        // nulled through — one resolution, both
                                        // sides of the move.
                                        let mut src_indices: Vec<u32> = {
                                            let mut v = vec![0];
                                            v.extend(resolved.gep_indices.iter().copied());
                                            v
                                        };

                                        self.null_noncloneable_owned_fields(
                                            place.local(),
                                            &struct_ir_type,
                                            &field_shahin_type,
                                            &mut src_indices,
                                        );
                                    }
                                }

                                _ => {
                                    // Arrays / enums / optionals with owned payloads

                                    // cannot be deep-copied here; keep the partial

                                    // move (null the source field).

                                    if let Operand::Copy(_, place) | Operand::Move(_, place) =
                                        object
                                    {
                                        // The same resolved chain addresses the
                                        // field on both sides of the read.
                                        let field_indices: Vec<u32> = {
                                            let mut v = vec![0];
                                            v.extend(resolved.gep_indices.iter().copied());
                                            v
                                        };

                                        self.null_owned_value(
                                            place.local(),
                                            &struct_ir_type,
                                            &field_shahin_type,
                                            &field_indices,
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Rvalue::StructConstruct {
                result_ty,

                struct_type,

                fields,
            } => {
                // Generate struct construction: store fields directly into destination

                // The dest is already an alloca for the variable, so we use it directly

                // AO-STRUCT-LAYOUT-01: `result_ty` is the authoritative TypeId of
                // the aggregate being built and used to be discarded here
                // (`result_ty: _`). It now leads the layout resolution.
                let struct_ir_type =
                    match self.resolve_aggregate_ir_type(struct_type, Some(*result_ty), None) {
                        Ok(ir) => ir,
                        Err(diagnostic) => {
                            self.backend_error = Some(diagnostic);
                            return;
                        }
                    };

                // Fill in each field directly into the destination

                for (field_name, field_value) in fields {
                    // Get the field value - need to handle local variables specially

                    // Local variables are pointers (allocas), so we need to load them first

                    let mut field_val: String;

                    let mut field_val_type: String;

                    let mut param_struct_clone: Option<ShahinType> = None;

                    match field_value {
                        Operand::Constant(_, c) => {
                            // Handle string constants specially - need to heap-allocate

                            if let Constant::String(s) = c {
                                let global_name = format!("@.str.{}", self.global_strings.len());

                                let len = s.len() + 1;

                                self.global_strings.push((global_name.clone(), s.clone()));

                                let ptr_reg = self.next_reg;

                                self.next_reg += 1;

                                self.ir_lines.push(format!(
                                    "  %{} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                                    ptr_reg, len, len, global_name
                                ));

                                let strdup_reg = self.next_reg;

                                self.next_reg += 1;

                                self.ir_lines.push(format!(
                                    "  %{} = call i8* @shahin_strdup(i8* %{})",
                                    strdup_reg, ptr_reg
                                ));

                                field_val = format!("%{}", strdup_reg);

                                field_val_type = "i8*".to_string();
                            } else {
                                field_val = self.constant_to_string(c);

                                // Determine type from constant

                                field_val_type = match c {
                                    Constant::Int(_) => "i64".to_string(),

                                    Constant::Float(_) => "double".to_string(),

                                    Constant::Bool(_) => "i1".to_string(),

                                    Constant::Char(_) => "i64".to_string(),

                                    Constant::String(_) => "i8*".to_string(),
                                };
                            }
                        }

                        Operand::Copy(_, place) | Operand::Move(_, place) => {
                            // For local variables, we need to load the value first

                            let place_str = self.place_to_string(place);

                            // Check if it's a local (starts with %)

                            if place.projection().is_empty() && place_str.starts_with('%') {
                                // Load the value from the pointer

                                let load_reg = self.next_reg;

                                self.next_reg += 1;

                                field_val_type = self.operand_to_type(field_value);

                                self.ir_lines.push(format!(
                                    "  %{} = load {}, {}* {}",
                                    load_reg, field_val_type, field_val_type, place_str
                                ));

                                field_val = format!("%{}", load_reg);
                            } else if let Some((field_ptr, field_ir_ty)) =
                                self.emit_field_address(place)
                            {
                                let load_reg = self.next_reg;
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  %{} = load {}, {}* {}",
                                    load_reg, field_ir_ty, field_ir_ty, field_ptr
                                ));
                                field_val_type = field_ir_ty;
                                field_val = format!("%{}", load_reg);
                            } else {
                                field_val = place_str;

                                field_val_type = self.operand_to_type(field_value);
                            }

                            // A struct literal field must own what it holds. A
                            // string read out of a by-value parameter is a
                            // borrow, so the aggregate gets its own duplicate;
                            // the caller still drops the parameter's field.
                            if self.borrowed_string_place(place) {
                                let dup_reg = self.next_reg;
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  %{} = call i8* @shahin_strdup(i8* {})",
                                    dup_reg, field_val
                                ));
                                field_val = format!("%{}", dup_reg);
                                field_val_type = "i8*".to_string();
                            }

                            // The aggregate now owns the value it stores. An
                            // owned value read out of a still-live local would
                            // give two owners. Only a real `Move`, or a
                            // single-read compiler temporary whose slot this
                            // instruction clears, may hand its contents to the
                            // aggregate; anything else has no deep-copy
                            // implementation and fails closed.
                            //
                            // Caller memory (a by-value parameter) is never
                            // transferred: the caller still destroys it. A
                            // string was duplicated above; a struct value gets
                            // its owned strings duplicated in place right after
                            // the store (see below). Arrays/enums/optionals
                            // have no deep copy, so they fail closed.
                            if let Some(src_ty) = self.place_shahin_type(place) {
                                if self.type_needs_null(&src_ty) {
                                    let duplicated_string = matches!(src_ty, ShahinType::Str)
                                        && self.place_root_is_parameter(place);
                                    if duplicated_string {
                                        // `borrowed_string_place` already gave
                                        // the aggregate its own copy above.
                                    } else if self.place_root_is_parameter(place) {
                                        if self.has_noncloneable_owned_leaf(&src_ty) {
                                            self.backend_error = Some(format!(
                                                "cannot transfer caller-owned parameter local {} \
                                                 into struct literal field '{}': its type has no \
                                                 deep-copy implementation \
                                                 (array/enum/optional)",
                                                place.local(),
                                                field_name
                                            ));
                                            return;
                                        }
                                        if matches!(src_ty, ShahinType::Struct(_, _)) {
                                            param_struct_clone = Some(src_ty.clone());
                                        }
                                    } else {
                                        match field_value {
                                            Operand::Move(_, _) => {}
                                            Operand::Copy(_, src)
                                                if src.projection().is_empty()
                                                    && self.local_is_dead_after_transfer(
                                                        src.local(),
                                                    ) =>
                                            {
                                                self.null_moved_place(place);
                                            }
                                            Operand::Copy(_, _) => {
                                                self.backend_error = Some(format!(
                                                    "cannot copy local {} into a struct literal \
                                                     field: both would own the same heap value \
                                                     and no deep-copy implementation exists",
                                                    place.local()
                                                ));
                                                return;
                                            }
                                            Operand::Constant(_, _) => {}
                                        }
                                    }
                                }
                            }
                        }
                    };

                    // AO-STRUCT-LAYOUT-01: slot, IR type and (for builtins) the
                    // canonical GEP chain all come from the one authority that
                    // produced `struct_ir_type` above, so the aggregate view and
                    // the index into it are the same resolution.
                    let resolved = match self.resolve_field_shape(
                        struct_type,
                        field_name,
                        Some(*result_ty),
                        None,
                    ) {
                        Ok(shape) => shape,
                        Err(diagnostic) => {
                            self.backend_error = Some(diagnostic);
                            return;
                        }
                    };
                    let field_type = resolved.ir_type.clone();
                    let gep_index_tokens: Vec<String> = resolved
                        .gep_indices
                        .iter()
                        .map(|idx| format!("i32 {}", idx))
                        .collect();

                    let field_reg = self.next_reg;

                    self.next_reg += 1;

                    // Use regular register numbering with proper struct type
                    let gep_suffix = gep_index_tokens.join(", ");
                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* {}, i32 0, {}",
                        field_reg, struct_ir_type, struct_ir_type, dest, gep_suffix
                    ));

                    // Convert value type to field type if they differ

                    let (store_val, store_type) = if field_val_type != field_type {
                        if field_val_type == "i8*" && field_type == "i64" {
                            let cast_reg = self.next_reg;

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  %{} = ptrtoint i8* {} to i64",
                                cast_reg, field_val
                            ));

                            (format!("%{}", cast_reg), "i64".to_string())
                        } else if field_val_type == "i64" && field_type == "i1" {
                            // BLK-1: canonical tag is i1; legacy paths may
                            // produce tag value as i64 0/1. Zext/narrow safely.
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  %{} = trunc i64 {} to i1", cast_reg, field_val));
                            (format!("%{}", cast_reg), "i1".to_string())
                        } else if field_val_type == "i1" && field_type == "i64" {
                            // The ShahinType may say i1, but boolean widening
                            // (`and`/`or`/`xor` of mixed i1/i64) can leave the
                            // actual IR value as i64. Detect that and skip the
                            // zext to avoid "defined as i64 but expected i1".
                            // Determine the actual IR type of field_val by scanning
                            // the emitted IR for its definition.
                            let mut actual_ty = String::new();
                            if field_val.starts_with('%') {
                                let needle = format!("{} =", field_val);
                                for l in self.ir_lines.iter().rev() {
                                    if l.contains(&needle) {
                                        // parse "  %N = OP TYPE ..."
                                        if let Some(eq) = l.find('=') {
                                            let rest = l[eq + 1..].trim();
                                            // first token is the opcode, second is type
                                            let toks: Vec<&str> = rest.split_whitespace().collect();
                                            if toks.len() >= 2 {
                                                actual_ty = toks[1].to_string();
                                            }
                                        }
                                    }
                                }
                            }
                            let already_wide = actual_ty == "i64";
                            if already_wide {
                                (field_val.clone(), "i64".to_string())
                            } else {
                                let cast_reg = self.next_reg;
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  %{} = zext i1 {} to i64",
                                    cast_reg, field_val
                                ));
                                (format!("%{}", cast_reg), "i64".to_string())
                            }
                        } else if field_val_type == "i64" && field_type.ends_with('*') {
                            // `AO-LEGACY-OPTION-CTOR-IFLET-01`: a slot that is not
                            // carried by this constructor is zeroed with an integer
                            // literal. When the slot's canonical type is an owning
                            // pointer (e.g. the `فشل` payload inside `نجاح`), storing
                            // the i64 straight into an `i8**` produced a
                            // type-mismatched store that llc happens to lower. Emit
                            // the conversion instead of relying on that leniency:
                            // the zero becomes a real null pointer.
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = inttoptr i64 {} to {}",
                                cast_reg, field_val, field_type
                            ));
                            (format!("%{}", cast_reg), field_type.clone())
                        } else if let (Some(from), Some(to)) = (
                            integer_ir_width(&field_val_type),
                            integer_ir_width(&field_type),
                        ) {
                            // A field of a different integer width must be
                            // converted before the store. Storing an `i32`
                            // value into an `i64*` field wrote 4 bytes and
                            // left the upper half as garbage (measured:
                            // 140703128616955 for -5).
                            let op = if to < from {
                                "trunc"
                            } else {
                                integer_widen_op(&field_val_type)
                            };
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = {} {} {} to {}",
                                cast_reg, op, field_val_type, field_val, field_type
                            ));
                            (format!("%{}", cast_reg), field_type.clone())
                        } else {
                            (field_val.clone(), field_val_type.clone())
                        }
                    } else {
                        (field_val.clone(), field_val_type.clone())
                    };

                    self.ir_lines.push(format!(
                        "  store {} {}, {}* %{}",
                        store_type, store_val, field_type, field_reg
                    ));

                    if let Some(src_ty) = &param_struct_clone {
                        // The aggregate owns its own copies of the parameter's
                        // strings; the caller still drops the originals.
                        let mut indices = vec![0u32];
                        self.clone_owned_strings_in_place(
                            &format!("%{}", field_reg),
                            &field_type,
                            src_ty,
                            &mut indices,
                        );
                    }
                }

                // No need to load - the struct is now in the destination
            }

            Rvalue::VirtualCall {
                result_ty,
                receiver,
                vtable: _,
                method_index,
                method_name: _,
                args,
            } => {
                // I10.4: VirtualCall - dynamic dispatch via trait object

                // INV-VC1: Never re-enters specialization pipeline

                let result_type_str = self.mir_type_to_ir(*result_ty);

                // Load vtable pointer from trait object (receiver + 8)

                let receiver_str = self.place_to_string(receiver);

                let vtable_ptr_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = getelementptr {{ i8*, i8* }}, {{ i8*, i8* }}* {}, i32 0, i32 1",
                    vtable_ptr_reg, receiver_str
                ));

                let vtable_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = load i8*, i8** %{}",
                    vtable_reg, vtable_ptr_reg
                ));

                // Load function pointer from VTable at offset (0x18 + method_index * 8)

                // VTable layout: drop_fn(0), size(8), align(16), methods start at 24

                let method_offset = 24 + (method_index * 8);

                let fn_ptr_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = getelementptr i8*, i8* %{}, i32 {}",
                    fn_ptr_reg, vtable_reg, method_offset
                ));

                let fn_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines
                    .push(format!("  %{} = load i8*, i8** %{}", fn_reg, fn_ptr_reg));

                // Cast function pointer to correct signature

                let arg_types: Vec<String> = args.iter().map(|a| self.operand_to_type(a)).collect();

                let sig = format!("{} (i8*, {})", result_type_str, arg_types.join(", "));

                let fn_cast_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = bitcast i8* %{} to {}*",
                    fn_cast_reg, fn_reg, sig
                ));

                // Load arguments

                let mut arg_strs = Vec::new();

                // First arg is the receiver (data_ptr)

                let data_ptr_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = getelementptr {{ i8*, i8* }}, {{ i8*, i8* }}* {}, i32 0, i32 0",
                    data_ptr_reg, receiver_str
                ));

                let data_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = load i8*, i8** %{}",
                    data_reg, data_ptr_reg
                ));

                arg_strs.push(format!("i8* %{}", data_reg));

                // Remaining args

                for arg in args {
                    let arg_str = self.operand_to_string(arg);

                    let arg_type = self.operand_to_type(arg);

                    // Load if it's a local

                    if arg_str.starts_with('%')
                        && !arg_str.contains('.')
                        && arg_str[1..].chars().all(|c| c.is_ascii_digit())
                    {
                        let load_reg = self.next_reg;

                        self.next_reg += 1;

                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* {}",
                            load_reg, arg_type, arg_type, arg_str
                        ));

                        arg_strs.push(format!("{} %{}", arg_type, load_reg));
                    } else {
                        arg_strs.push(format!("{} {}", arg_type, arg_str));
                    }
                }

                // Perform indirect call

                let call_result_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = call {} %{}({})",
                    call_result_reg,
                    result_type_str,
                    fn_cast_reg,
                    arg_strs.join(", ")
                ));

                // Store result

                self.ir_lines.push(format!(
                    "  store {} {}, {}* {}",
                    result_type_str,
                    format!("%{}", call_result_reg),
                    result_type_str,
                    dest
                ));
            }
        }
    }

    fn generate_numeric_array_push_move_ir(
        &mut self,
        args: &[Operand],
        destination: Option<&(Place, BlockId)>,
        target: BlockId,
        return_type: Option<crate::type_id::CompilerTypeId>,
    ) {
        let mut invalid = || {
            self.backend_error = Some(
                "shahin_array_push_move requires a void call with Array(Number or Str), a direct Move source of the same element type, and generated element size 8"
                    .to_string(),
            );
        };
        if args.len() != 3 || destination.is_some() {
            invalid();
            return;
        }
        let Some(ret_ty) = return_type else {
            invalid();
            return;
        };
        if !matches!(
            self.type_arena.type_id_to_shahin_type(ret_ty),
            ShahinType::Void
        ) {
            invalid();
            return;
        }
        let (Operand::Copy(array_ty, array_place), Operand::Move(source_ty, source_place)) =
            (&args[0], &args[1])
        else {
            invalid();
            return;
        };
        let array_elem = match self.type_arena.type_id_to_shahin_type(*array_ty) {
            ShahinType::Array(element, _) => Some(element.as_ref().clone()),
            _ => None,
        };
        let source_type = self.type_arena.type_id_to_shahin_type(*source_ty);
        let supported = matches!(array_elem, Some(ShahinType::Number) | Some(ShahinType::Str));
        if !supported
            || array_elem.as_ref() != Some(&source_type)
            || !array_place.is_simple()
            || !source_place.is_simple()
            || array_place.local() == source_place.local()
            || !matches!(&args[2], Operand::Constant(_, Constant::Int(8)))
        {
            invalid();
            return;
        }

        let array_ptr = self.place_to_string(array_place);
        let source_ptr = self.place_to_string(source_place);
        let array_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = load i8*, i8** {}", array_reg, array_ptr));
        let status_reg = self.next_reg;
        self.next_reg += 1;
        self.ir_lines.push(format!(
            "  %{} = call i64 @shahin_array_push_move(i8* %{}, i64* {}, i64 8)",
            status_reg, array_reg, source_ptr
        ));
        let ok_reg = self.next_reg;
        self.next_reg += 1;
        let label_id = self.next_reg;
        self.next_reg += 1;
        self.ir_lines
            .push(format!("  %{} = icmp eq i64 %{}, 1", ok_reg, status_reg));
        self.ir_lines.push(format!(
            "  br i1 %{}, label %array_push_move_ok_{}, label %array_push_move_trap_{}",
            ok_reg, label_id, label_id
        ));
        self.ir_lines
            .push(format!("array_push_move_trap_{}:", label_id));
        self.ir_lines.push("  call void @llvm.trap()".to_string());
        self.ir_lines.push("  unreachable".to_string());
        self.ir_lines
            .push(format!("array_push_move_ok_{}:", label_id));
        self.ir_lines.push(format!("  br label %block_{}", target));
    }

    /// Generate IR for terminator

    fn generate_terminator_ir(&mut self, term: &Terminator) {
        match term {
            Terminator::Goto(target) => {
                self.ir_lines.push(format!("  br label %block_{}", target));
            }

            Terminator::SwitchInt {
                discr,

                targets,

                otherwise,
            } => {
                let discr_val_raw = self.operand_to_string(discr);

                let discr_type = self.operand_to_type(discr);

                // If discr is a local, we MUST load it!

                let is_local = discr_val_raw.starts_with('%')
                    && !discr_val_raw.contains(".")
                    && discr_val_raw[1..].chars().all(|c| c.is_ascii_digit());

                let discr_val = if is_local {
                    let load_reg = format!("%{}", self.next_reg);

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  {} = load {}, {}* {}",
                        load_reg, discr_type, discr_type, discr_val_raw
                    ));

                    load_reg
                } else {
                    discr_val_raw
                };

                self.ir_lines.push(format!(
                    "  switch {} {}, label %block_{} [",
                    discr_type, discr_val, otherwise
                ));

                for (val, target) in targets {
                    self.ir_lines.push(format!(
                        "    {} {}, label %block_{}",
                        discr_type, val, target
                    ));
                }

                self.ir_lines.push("  ]".to_string());
            }

            Terminator::Call {
                func,

                args,

                destination,

                target,

                unwind: _,

                return_type,
            } => {
                // Handle special case: -1 indicates print function

                let mut func_str = if let Operand::Constant(_, Constant::Int(-1)) = func {
                    // Check first argument type to decide between print_i64 and print_str

                    if args.len() > 0 {
                        let arg_type = self.operand_to_type(&args[0]);

                        if arg_type == "i8*" {
                            "@print_str".to_string()
                        } else if arg_type == "double" {
                            "@print_double".to_string()
                        } else {
                            "@print_i64".to_string()
                        }
                    } else {
                        "@print_i64".to_string()
                    }
                } else if let Operand::Constant(_, Constant::String(fn_name)) = func {
                    // Map Arabic function names to C runtime functions

                    // The fn_name is already sanitized, so we need to match against sanitized forms

                    let mapped_name = if fn_name.contains(
                        "645x635x641x648x641x647_x62bx646x627x626x64ax647_x627x639x645x62fx647",
                    ) {
                        // This is "مصفوفة_ثنائية_أعمدة" sanitized.
                        "shahin_array2d_cols".to_string()
                    } else if fn_name
                        .contains("645x635x641x648x641x647_x62bx646x634x635x62fx62ax633x62fx647")
                    {
                        // This is "مصفوفة_ثنائية_صفوف" sanitized.
                        "shahin_array2d_rows".to_string()
                    } else if fn_name
                        .contains("645x635x641x648x641x647_x62bx646x627x626x64ax631x645x634")
                    {
                        // This is "مصفوفة_ثنائية_حرر" sanitized.
                        "shahin_array2d_free".to_string()
                    } else if fn_name.contains("645x635x641x648x641x647_x627x62dx635x644") {
                        // This is "مصفوفة_احصل" sanitized.
                        "shahin_array_get".to_string()
                    } else if fn_name.contains("645x635x641x648x641x647_x637x648x644") {
                        // This is "مصفوفة_طول" sanitized.
                        "shahin_array_length".to_string()
                    } else if fn_name.contains("645x635x641x648x641x647_x62cx62fx64ax62fx647") {
                        // This is "مصفوفة_جديدة" sanitized.
                        "shahin_array_new".to_string()
                    } else if fn_name.contains("645x635x641x648x641x647_x639x649x646") {
                        // This is "مصفوفة_عين" sanitized.
                        "shahin_array_set".to_string()
                    } else if fn_name.contains("645x635x641x648x641x647_x627x636x641") {
                        // This is "مصفوفة_اضف" sanitized.
                        "shahin_array_push".to_string()
                    } else if self.type_arena.is_c_extern_symbol(fn_name) {
                        // F1: C-bound extern symbol — use verbatim, no sanitization.
                        fn_name.to_string()
                    } else {
                        // MIR producers may pass a raw Arabic generic instance
                        // name (e.g. جمع__ad_ad). Normalize it at the LLVM
                        // boundary exactly as function definitions are normalized.
                        self.sanitize_name(fn_name)
                    };

                    format!("@{}", mapped_name)
                } else {
                    let raw_name = self.operand_to_string(func);

                    if raw_name.starts_with('@') {
                        // Check if already a sanitized name (starts with w_ or shahin_ or print_ etc.)

                        let name_without_at = raw_name.trim_start_matches('@');

                        if name_without_at.starts_with("w_")
                            || name_without_at.starts_with("shahin_")
                            || name_without_at.starts_with("print_")
                            || name_without_at.starts_with("read_")
                        {
                            // Already sanitized - use as-is

                            raw_name
                        } else if name_without_at
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        {
                            // Name is ASCII-safe but not sanitized - sanitize it

                            format!("@{}", NameSanitizer::sanitize(name_without_at))
                        } else {
                            // Need to sanitize Arabic name

                            format!("@{}", NameSanitizer::sanitize(name_without_at))
                        }
                    } else {
                        // Sanitize function name

                        let sanitized = NameSanitizer::sanitize(&raw_name);

                        // Avoid double-prefixing if already sanitized

                        if sanitized.starts_with("w_w_") {
                            format!("@{}", &sanitized[1..])
                        } else {
                            format!("@{}", sanitized)
                        }
                    }
                };

                let callee_name = func_str.trim_start_matches('@').to_string();
                let c_bound_callee = self.type_arena.is_c_extern_symbol(&callee_name);

                if func_str == "@shahin_array_push_move" {
                    self.generate_numeric_array_push_move_ir(
                        args,
                        destination.as_ref(),
                        *target,
                        *return_type,
                    );
                    return;
                }

                // Process args - load values from pointers for function calls

                // Each arg needs to be: type value

                let mut args_str: Vec<String> = Vec::new();

                let mut moved_args: Vec<Place> = Vec::new();

                for (arg_index, a) in args.iter().enumerate() {
                    // Check if this is a string constant - need special handling

                    let arg_type = self.operand_to_type(a);

                    let move_place = if let Operand::Move(_, place) = a {
                        Some(place.clone())
                    } else {
                        None
                    };

                    // P3/F2: `خيط_شغّل(closure, arg)` passes the closure's
                    // function symbol as an opaque pointer, never as a string
                    // global. Only a lowered closure marker is accepted here.
                    if func_str == "@shahin_thread_spawn" && arg_index == 0 {
                        let closure_symbol = match a {
                            Operand::Constant(_, Constant::String(name)) => {
                                let symbol = self.sanitize_name(name);
                                if symbol.starts_with("w_closure_") {
                                    Some(symbol)
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        };
                        let Some(symbol) = closure_symbol else {
                            self.backend_error = Some(
                                "shahin_thread_spawn: first argument is not a lowered closure function symbol"
                                    .to_string(),
                            );
                            return;
                        };
                        args_str.push(format!("i8* @{}", symbol));
                        continue;
                    }

                    if let Operand::Constant(_, Constant::String(s)) = a {
                        let global_name = format!("@.str.arg{}", self.global_strings.len());

                        let len = s.len() + 1;

                        self.global_strings.push((global_name.clone(), s.clone()));

                        let ptr_var = format!("%str_arg_{}", self.global_strings.len());

                        self.ir_lines.push(format!(
                            "  {} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                            ptr_var, len, len, global_name
                        ));

                        // These audited file APIs and C-bound externs borrow
                        // literal inputs for the call only; none mutates or
                        // retains the global string.
                        if c_bound_callee
                            || matches!(
                                func_str.as_str(),
                                "@shahin_file_read"
                                    | "@shahin_file_read_all"
                                    | "@shahin_file_write"
                                    | "@shahin_file_write_all"
                                    | "@shahin_file_write_handle"
                                    | "@shahin_file_write_text"
                                    | "@shahin_file_open"
                                    | "@shahin_file_open_mode"
                                    | "@shahin_file_delete"
                                    | "@shahin_file_size"
                                    | "@shahin_file_exists"
                                    | "@shahin_file_exists_path"
                                    | "@shahin_dir_create"
                                    | "@shahin_dir_exists"
                                    | "@shahin_dir_exists_c"
                                    | "@shahin_file_delete_c"
                                    | "@shahin_dir_create_c"
                                    | "@shahin_file_write_all_bytes"
                                    | "@shahin_env_get"
                                    | "@shahin_env_set"
                                    | "@shahin_env_remove"
                                    | "@shahin_str_match"
                                    | "@shahin_json_parse"
                                    | "@shahin_json_string"
                                    | "@shahin_json_object_set"
                                    | "@shahin_json_object_get"
                                    | "@shahin_json_object_has"
                                    | "@shahin_tcp_connect"
                                    | "@shahin_tcp_send"
                            )
                        {
                            args_str.push(format!("i8* {}", ptr_var));
                        } else {
                            let strdup_var = format!("%strdup_arg_{}", self.global_strings.len());

                            self.ir_lines.push(format!(
                                "  {} = call i8* @shahin_strdup(i8* {})",
                                strdup_var, ptr_var
                            ));

                            args_str.push(format!("i8* {}", strdup_var));
                        }
                    } else {
                        if let Operand::Copy(_, source) | Operand::Move(_, source) = a {
                            if !source.projection().is_empty() {
                                let Some((source_ptr, source_type)) =
                                    self.emit_field_address(source)
                                else {
                                    self.backend_error = Some(format!(
                                        "unsupported projected call argument: cannot resolve source path {:?} on local {}",
                                        source.projection(), source.local()
                                    ));
                                    return;
                                };
                                if source_type != arg_type {
                                    self.backend_error = Some(format!(
                                        "projected call argument type mismatch: source {:?} has {}, expected {}",
                                        source.projection(), source_type, arg_type
                                    ));
                                    return;
                                }
                                let load_reg = self.next_reg;
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  %{} = load {}, {}* {}",
                                    load_reg, source_type, source_type, source_ptr
                                ));
                                args_str.push(format!("{} %{}", arg_type, load_reg));
                                if let Some(place) = move_place {
                                    moved_args.push(place);
                                }
                                continue;
                            }
                        }

                        let arg_str = self.operand_to_string(a);

                        // Check if this is a local register (numeric) that needs loading

                        // Local registers are allocas and need to be loaded

                        let is_local = arg_str.starts_with('%')
                            && !arg_str.contains(".")
                            && arg_str[1..].chars().all(|c| c.is_ascii_digit());

                        if is_local {
                            // This is a local register - we need to load the value

                            let load_reg = format!("%{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  {} = load {}, {}* {}",
                                load_reg, arg_type, arg_type, arg_str
                            ));

                            // Include the type in the call argument

                            args_str.push(format!("{} {}", arg_type, load_reg));

                            if let Some(place) = move_place {
                                moved_args.push(place);
                            }
                        } else {
                            // Already a value or constant - include type

                            args_str.push(format!("{} {}", arg_type, arg_str));

                            if let Some(place) = move_place {
                                moved_args.push(place);
                            }
                        }
                    }
                }

                // Coerce argument ABI types to the callee's declared parameters
                // (`declare` line / MIR signature): integer widths in both
                // directions (عدد32 <-> عدد64) plus float-width casts. For
                // C-bound externs any remaining mismatch (pointer<->integer,
                // aggregate, or a missing declaration) fails closed instead of
                // emitting a mismatched call.
                {
                    let name = func_str.trim_start_matches('@');
                    let param_types = self.call_param_ir_types(name, args_str.len());
                    if c_bound_callee && param_types.len() != args_str.len() {
                        self.backend_error = Some(format!(
                            "C ABI call to '{}': توقيع المعاملات المعلن غير متاح (عدد المعاملات {})",
                            name,
                            args_str.len()
                        ));
                        return;
                    }
                    if param_types.len() == args_str.len() {
                        for (i, param_ty) in param_types.iter().enumerate() {
                            let Some(arg) = args_str.get_mut(i) else {
                                break;
                            };
                            let Some((arg_ty, arg_val)) = arg.split_once(' ') else {
                                continue;
                            };
                            if arg_ty == param_ty.as_str() {
                                continue;
                            }
                            let cast = match (integer_ir_width(param_ty), integer_ir_width(arg_ty))
                            {
                                (Some(to), Some(from)) => {
                                    if to == from {
                                        None
                                    } else {
                                        // Signed values widen with `sext` and
                                        // narrow with `trunc`; booleans/bytes
                                        // keep the `zext` widening.
                                        let op = if to < from {
                                            "trunc"
                                        } else {
                                            integer_widen_op(arg_ty)
                                        };
                                        Some(format!(
                                            "{} {} {} to {}",
                                            op, arg_ty, arg_val, param_ty
                                        ))
                                    }
                                }
                                _ => {
                                    let arg_float =
                                        matches!(arg_ty, "float" | "double" | "f32" | "f64");
                                    let param_float = matches!(
                                        param_ty.as_str(),
                                        "float" | "double" | "f32" | "f64"
                                    );
                                    if arg_float && param_float {
                                        // C ABI accepts double only; defensive
                                        // width handling if another spelling appears.
                                        let from_bits = if arg_ty == "float" || arg_ty == "f32" {
                                            32
                                        } else {
                                            64
                                        };
                                        let to_bits = if param_ty == "float" || param_ty == "f32" {
                                            32
                                        } else {
                                            64
                                        };
                                        if from_bits == to_bits {
                                            None
                                        } else if from_bits < to_bits {
                                            Some(format!(
                                                "fpext {} {} to {}",
                                                arg_ty, arg_val, param_ty
                                            ))
                                        } else {
                                            Some(format!(
                                                "fptrunc {} {} to {}",
                                                arg_ty, arg_val, param_ty
                                            ))
                                        }
                                    } else if c_bound_callee {
                                        self.backend_error = Some(format!(
                                            "C ABI call to '{}': لا يمكن تحويل المعامل {} من '{}' إلى النوع المعلن '{}'",
                                            name,
                                            i + 1,
                                            arg_ty,
                                            param_ty
                                        ));
                                        return;
                                    } else {
                                        None
                                    }
                                }
                            };
                            let Some(cast_op) = cast else {
                                continue;
                            };
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!("  %{} = {}", cast_reg, cast_op));
                            *arg = format!("{} %{}", param_ty, cast_reg);
                        }
                    }
                }

                // The runtime stores ONE 8-byte word per numeric array element,
                // but the value can arrive at a narrower integer width
                // (`عدد32`). Passing `i32 %v` set only the low half of the
                // argument register, so the slot kept garbage above it
                // (measured: `م[0] = س` with س = -5 read back as 4294967291).
                // Widen every integer element value to the word width.
                // A container store takes ownership of the element it holds:
                // the array's drop frees every element, so handing it a
                // binding's string pointer would make the binding and the array
                // two owners of one allocation. A `نص` value read from a place
                // is therefore duplicated here (literal arguments were already
                // duplicated above).
                //
                // An ARRAY element is an owning runtime handle with no shallow
                // duplicate: the container receives a deep clone, so it and the
                // source temporary/binding release independent descriptors.
                // Installing the handle itself would leave one `data` buffer
                // owned by two descriptors (double free), and `strdup`ing the
                // descriptor bytes is not a duplicate either.
                //
                // NOTE: this store handling (deep clone + slot release) runs
                // BEFORE the array-word normalization below, so the nested-array
                // branch still sees the original `i8* %reg` and can clone it.
                // Normalization (ptrtoint) happens after, on the cloned value.
                if func_str.contains("shahin_array_set") {
                    let element_kind = match args.get(2) {
                        Some(Operand::Copy(ty, _)) => {
                            Some(self.type_arena.type_id_to_shahin_type(*ty))
                        }
                        // A string literal argument is already `i8*` and was
                        // duplicated above; it is still an owned `نص` element.
                        Some(Operand::Constant(_, Constant::String(_))) => Some(ShahinType::Str),
                        _ => None,
                    };
                    let mut boxed_element = false;
                    if let Some(kind) = &element_kind {
                        if Self::array_element_needs_boxing(kind) {
                            if !self.type_deep_cloneable(kind) {
                                self.backend_error = Some(format!(
                                    "لا يمكن تخزين قيمة من نوع '{}' داخل مصفوفة: النوع يملك بيانات لا يوجد لها نسخ عميق بعد",
                                    kind
                                ));
                                return;
                            }
                            let Some(value_arg) = args_str.get(2).cloned() else {
                                self.backend_error = Some(
                                    "array store lost its value argument while boxing the element"
                                        .to_string(),
                                );
                                return;
                            };
                            let Some((value_ir, value)) = value_arg.rsplit_once(' ') else {
                                self.backend_error = Some(format!(
                                    "array store value for boxed element is not an LLVM value: '{value_arg}'"
                                ));
                                return;
                            };
                            let box_reg = self.emit_aggregate_box(value, value_ir, kind);
                            if let Some(slot) = args_str.get_mut(2) {
                                *slot = format!("i8* {}", box_reg);
                            }
                            boxed_element = true;
                        }
                    }
                    if boxed_element {
                        // The incoming box is a private copy; release the box the
                        // slot owned (fields first, then the allocation). The
                        // plain setter then installs the new pointer word.
                        let array_arg = args_str.get(0).cloned().unwrap_or_default();
                        let index_arg = args_str.get(1).cloned().unwrap_or_default();
                        if let Some(kind) = &element_kind {
                            self.emit_array_box_slot_release(&array_arg, &index_arg, kind);
                        }
                    } else {
                        match element_kind {
                            Some(ShahinType::Str) => {
                                // A literal argument was already duplicated by the
                                // generic constant path and is not owned by any
                                // place; duplicating again would leak the first copy.
                                let needs_dup = matches!(args.get(2), Some(Operand::Copy(_, _)));
                                if let Some(value_arg) = args_str.get_mut(2) {
                                    if let Some(src) = value_arg.strip_prefix("i8* ") {
                                        if needs_dup {
                                            let dup_reg = format!("%{}", self.next_reg);
                                            self.next_reg += 1;
                                            self.ir_lines.push(format!(
                                                "  {} = call i8* @shahin_strdup(i8* {})",
                                                dup_reg, src
                                            ));
                                            *value_arg = format!("i8* {}", dup_reg);
                                        }
                                        // The array owns every string slot, so a store
                                        // must release the element it replaces. The
                                        // legacy setter overwrites without freeing,
                                        // leaking the previous allocation on `م[0] = ...`.
                                        func_str = "@shahin_array_set_owned".to_string();
                                    }
                                }
                            }
                            Some(ShahinType::Array(inner, _)) => {
                                // A Move transfers the descriptor; only a Copy must
                                // be duplicated so source and slot do not share it.
                                if matches!(args.get(2), Some(Operand::Copy(_, _))) {
                                    if let Some(value_arg) = args_str.get_mut(2) {
                                        if let Some(src) = value_arg.strip_prefix("i8* %") {
                                            if let Ok(src_reg) = src.trim().parse::<usize>() {
                                                let fresh =
                                                    self.emit_array_handle_clone(src_reg, &inner);
                                                *value_arg = format!("i8* {}", fresh);
                                            }
                                        }
                                    }
                                }
                                // The slot owned the descriptor it replaces; release
                                // that nested container (buffer + elements) instead of
                                // letting the overwrite orphan it.
                                let array_arg = args_str.get(0).cloned().unwrap_or_default();
                                let index_arg = args_str.get(1).cloned().unwrap_or_default();
                                self.emit_array_slot_release(&array_arg, &index_arg, &inner);
                            }
                            Some(ShahinType::Generic(name, params))
                                if params.len() == 1
                                    && ShahinType::is_builtin_collection_type(&name, 1) =>
                            {
                                let inner = params[0].clone();
                                if matches!(args.get(2), Some(Operand::Copy(_, _))) {
                                    if let Some(value_arg) = args_str.get_mut(2) {
                                        if let Some(src) = value_arg.strip_prefix("i8* %") {
                                            if let Ok(src_reg) = src.trim().parse::<usize>() {
                                                let fresh =
                                                    self.emit_array_handle_clone(src_reg, &inner);
                                                *value_arg = format!("i8* {}", fresh);
                                            }
                                        }
                                    }
                                }
                                let array_arg = args_str.get(0).cloned().unwrap_or_default();
                                let index_arg = args_str.get(1).cloned().unwrap_or_default();
                                self.emit_array_slot_release(&array_arg, &index_arg, &inner);
                            }
                            _ => {
                                // Raw pointers are non-owning words, not strings.
                                // Their value must be preserved exactly in the slot.
                            }
                        }
                    }
                }

                if func_str == "@shahin_array_push" {
                    let element_kind = match args.get(1) {
                        Some(Operand::Copy(ty, _)) => {
                            Some(self.type_arena.type_id_to_shahin_type(*ty))
                        }
                        Some(Operand::Constant(_, Constant::String(_))) => Some(ShahinType::Str),
                        _ => None,
                    };
                    if let Some(kind) = element_kind {
                        if Self::array_element_needs_boxing(&kind) {
                            if !self.type_deep_cloneable(&kind) {
                                self.backend_error = Some(format!(
                                    "لا يمكن إضافة قيمة من نوع '{}' إلى مصفوفة: النوع يملك بيانات لا يوجد لها نسخ عميق بعد",
                                    kind
                                ));
                                return;
                            }
                            let Some(value_arg) = args_str.get(1).cloned() else {
                                self.backend_error = Some(
                                    "array push lost its value argument while boxing the element"
                                        .to_string(),
                                );
                                return;
                            };
                            let Some((value_ir, value)) = value_arg.rsplit_once(' ') else {
                                self.backend_error = Some(format!(
                                    "array push value for boxed element is not an LLVM value: '{value_arg}'"
                                ));
                                return;
                            };
                            let box_reg = self.emit_aggregate_box(value, value_ir, &kind);
                            if let Some(slot) = args_str.get_mut(1) {
                                *slot = format!("i8* {}", box_reg);
                            }
                        } else if let Some(inner) = Self::nested_container_element(&kind) {
                            if matches!(args.get(1), Some(Operand::Copy(_, _))) {
                                if let Some(value_arg) = args_str.get_mut(1) {
                                    if let Some(src) = value_arg.strip_prefix("i8* %") {
                                        if let Ok(src_reg) = src.trim().parse::<usize>() {
                                            let fresh =
                                                self.emit_array_handle_clone(src_reg, &inner);
                                            *value_arg = format!("i8* {}", fresh);
                                        }
                                    }
                                }
                            }
                        } else if matches!(kind, ShahinType::Str)
                            && matches!(args.get(1), Some(Operand::Copy(_, _)))
                        {
                            if let Some(value_arg) = args_str.get_mut(1) {
                                if let Some(src) = value_arg.strip_prefix("i8* ") {
                                    let dup_reg = format!("%{}", self.next_reg);
                                    self.next_reg += 1;
                                    self.ir_lines.push(format!(
                                        "  {} = call i8* @shahin_strdup(i8* {})",
                                        dup_reg, src
                                    ));
                                    *value_arg = format!("i8* {}", dup_reg);
                                }
                            }
                        }
                    }
                }

                let array_word_arg = if matches!(
                    func_str.as_str(),
                    "@shahin_array_set" | "@shahin_array_set_owned"
                ) {
                    Some(2usize)
                } else if func_str == "@shahin_array_push" {
                    Some(1usize)
                } else {
                    None
                };
                if let Some(index) = array_word_arg {
                    if let Some(arg) = args_str.get_mut(index) {
                        if let Some((arg_ty, arg_val)) = arg.clone().split_once(' ') {
                            if let Some(from) = integer_ir_width(arg_ty) {
                                if from != 64 {
                                    let op = if 64 < from {
                                        "trunc"
                                    } else {
                                        integer_widen_op(arg_ty)
                                    };
                                    let cast_reg = self.next_reg;
                                    self.next_reg += 1;
                                    self.ir_lines.push(format!(
                                        "  %{} = {} {} {} to i64",
                                        cast_reg, op, arg_ty, arg_val
                                    ));
                                    *arg = format!("i64 %{}", cast_reg);
                                }
                            } else if arg_ty.ends_with('*') {
                                // Pointer element value: pass its word as i64.
                                let cast_reg = self.next_reg;
                                self.next_reg += 1;
                                self.ir_lines.push(format!(
                                    "  %{} = ptrtoint {} {} to i64",
                                    cast_reg, arg_ty, arg_val
                                ));
                                *arg = format!("i64 %{}", cast_reg);
                            }
                        }
                    }
                }

                // A boxed element is allocated on first touch. The element
                // size is a property of the static element type, not of any
                // operand, so the backend appends it to the MIR call's two
                // arguments (array, index).
                if func_str == "@shahin_array_element_box" && args_str.len() == 2 {
                    let element_ty = match args.first() {
                        Some(Operand::Copy(ty, _)) | Some(Operand::Move(ty, _)) => {
                            let container = self.type_arena.type_id_to_shahin_type(*ty);
                            Self::nested_container_element(&container)
                        }
                        _ => None,
                    };
                    let Some(element_ty) = element_ty else {
                        self.backend_error = Some(
                            "shahin_array_element_box cannot resolve the element type of its array argument"
                                .to_string(),
                        );
                        return;
                    };
                    if Self::array_element_needs_boxing(&element_ty) {
                        if !self.type_deep_cloneable(&element_ty) {
                            self.backend_error = Some(format!(
                                "لا يمكن الوصول إلى عنصر من نوع '{}' داخل مصفوفة: النوع يملك بيانات لا يوجد لها نسخ عميق بعد",
                                element_ty
                            ));
                            return;
                        }
                        let element_ir = self.shahin_type_to_ir(&element_ty);
                        let size_ptr = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = getelementptr {}, {}* null, i32 1",
                            size_ptr, element_ir, element_ir
                        ));
                        let size_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = ptrtoint {}* %{} to i64",
                            size_reg, element_ir, size_ptr
                        ));
                        args_str.push(format!("i64 %{}", size_reg));
                    } else {
                        self.backend_error = Some(format!(
                            "shahin_array_element_box requested for a non-boxed element type '{}'",
                            element_ty
                        ));
                        return;
                    }
                }

                // A container store takes ownership of the element it holds:
                // the array's drop frees every element, so handing it a
                // binding's string pointer would make the binding and the array
                // two owners of one allocation. A `نص` value read from a place
                // is therefore duplicated here (literal arguments were already
                // duplicated above).
                //
                // An ARRAY element is an owning runtime handle with no shallow
                // duplicate: the container receives a deep clone, so it and the
                // source temporary/binding release independent descriptors.
                // Installing the handle itself would leave one `data` buffer
                // owned by two descriptors (double free), and `strdup`ing the
                // descriptor bytes is not a duplicate either.

                // `مصفوفة_اضف` KEEPS the appended value: push copies the
                // pointer-sized element into the array buffer, and the array's
                // own drop releases every element. A string read from a place
                // would then be owned by both the binding and the array (the
                // binding's drop and the element sweep free one allocation —
                // a double free), so duplicate it here. Literal arguments were
                // already duplicated by the generic constant path. An owned
                // binding that could instead be moved is duplicated too: safe,
                // at the cost of one copy.
                // Check if function returns a value and we have a destination

                let has_destination = destination.is_some();

                // Determine if this is a struct return that needs sret

                // Check the destination ShahinType - only Struct types use sret

                let mut needs_sret = false;

                let mut sret_ret_type = String::new();

                let mut sret_dest_str = String::new();

                if let Some((place, _)) = destination {
                    let local = place.local();

                    if let Some(shahin_ty) = self.local_shahin_types.get(&local) {
                        // A boxed array read returns an `i8*` to the element box,
                        // not a by-value aggregate, so the destination must not
                        // be passed as an sret pointer to `shahin_array_get`.
                        if matches!(shahin_ty, ShahinType::Struct(_, _))
                            && !func_str.contains("shahin_array_get")
                        {
                            needs_sret = true;

                            if let Some(ty) = self.local_types.get(&local) {
                                sret_ret_type = ty.clone();
                            }

                            sret_dest_str = self.place_to_string(place);
                        }
                    }
                }

                // Check if this is a void function (print, array_set, etc.)

                // by looking at function_return_types from semantic analysis

                let func_name_for_lookup = func_str.trim_start_matches('@');

                let is_void_function = {
                    // First check: hardcoded list of known void functions (including Arabic->English mappings)

                    if func_str.contains("print_i64")
                        || func_str.contains("print_double")
                        || func_str.contains("print_str")
                        || func_str.contains("shahin_array_set")
                        || func_str.contains("shahin_dict_add")
                        || func_str.contains("shahin_dict_delete")
                        || func_str.contains("shahin_free")
                        || func_str.contains("shahin_copy_memory")
                        || func_str.contains("exit")
                        || func_str.contains("اطبع_عدد")
                        || func_str.contains("اطبع_نص")
                        || func_str.contains("اطبع_عشري")
                    {
                        true
                    } else {
                        // Second check: function_return_types from semantic analyzer

                        let ret_type_opt = self.function_return_types.get(func_name_for_lookup);

                        match ret_type_opt {
                            Some(ret_type) => {
                                // Check if return type is Void

                                matches!(ret_type, ShahinType::Void)
                            }

                            None => false,
                        }
                    }
                };

                if needs_sret {
                    // sret call: pass destination pointer as first arg, call is void

                    // sret_dest_str is already computed as the destination's alloca pointer

                    if !sret_dest_str.is_empty() {
                        let mut sret_args = args_str.clone();

                        sret_args.insert(0, format!("{}* {}", sret_ret_type, sret_dest_str));

                        self.ir_lines.push(format!(
                            "  call void @{}({})",
                            func_str.trim_start_matches('@'),
                            sret_args.join(", ")
                        ));

                        for place in &moved_args {
                            self.null_moved_place(place);
                        }

                        if let Some((_place, block)) = destination {
                            self.ir_lines.push(format!("  br label %block_{}", block));
                        }
                    }

                // M1-ABI-AUTHORITY / A.4: the former `&& !is_dest_void` term is
                // removed deliberately. `is_dest_void` was
                // `local_types[dest_local] == "void"`, and `ret_type` below is
                // derived from that same map and the same local, so
                // `is_dest_void` is equivalent to `ret_type == "void"`. Keeping
                // the term would pre-empt this branch: a destination-typed-void
                // call would fall through to the legacy trailing `else` and the
                // `ret_type == "void"` clause below would be unreachable for
                // exactly the cases A.4 introduces it to handle. Removing it
                // makes the canonical return type the single decision point for
                // destination-carrying calls; the trailing `else` still serves
                // the `!has_destination` and `is_void_function` cases.
                } else if has_destination && !is_void_function {
                    // Function returns a value - capture it

                    // Get the return type from the destination's allocation type

                    let ret_type = if let Some((place, _block)) = destination {
                        let Place::Local {
                            local,
                            projection: _,
                        } = place;

                        // Special case for shahin_char_at - always returns i64

                        if func_str.contains("shahin_char_at") {
                            "i64".to_string()
                        } else {
                            // Get the type from local_types

                            self.local_types
                                .get(local)
                                .cloned()
                                .unwrap_or("i64".to_string())
                        }
                    } else {
                        "i64".to_string()
                    };

                    // A boxed aggregate element comes back from `shahin_array_get`
                    // as an `i8*` pointing at the element's heap box. The
                    // destination is a by-value aggregate slot, so the read is a
                    // copy-out of the box plus an independent copy of every
                    // owning field; the array keeps its element.
                    let boxed_read_target = if func_str.contains("shahin_array_get") {
                        match destination {
                            Some((Place::Local { local, projection }, _))
                                if projection.is_empty() =>
                            {
                                match self.local_shahin_types.get(local).cloned() {
                                    Some(ty) if Self::array_element_needs_boxing(&ty) => {
                                        if !self.type_deep_cloneable(&ty) {
                                            self.backend_error = Some(format!(
                                                "indexed read into binding of local {local}: element type has no deep-copy implementation"
                                            ));
                                            return;
                                        }
                                        Some(ty)
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    } else {
                        None
                    };
                    let boxed_handle_target = if func_str == "@shahin_array_element_box" {
                        match destination {
                            Some((Place::Local { local, projection }, _))
                                if projection.is_empty() =>
                            {
                                match self.local_shahin_types.get(local).cloned() {
                                    Some(ShahinType::Pointer(inner)) => Some(*inner),
                                    _ => {
                                        self.backend_error = Some(format!(
                                            "shahin_array_element_box destination local {local} is not a typed element handle"
                                        ));
                                        return;
                                    }
                                }
                            }
                            _ => {
                                self.backend_error = Some(
                                    "shahin_array_element_box requires a simple typed-handle destination"
                                        .to_string(),
                                );
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    let ret_type = if boxed_read_target.is_some() || boxed_handle_target.is_some() {
                        "i8*".to_string()
                    } else {
                        ret_type
                    };
                    // Some C predicates expose int64_t (0/1) while Shahin
                    // stores their result as i1. Keep the external call ABI at
                    // i64, then normalize explicitly at the language boundary.
                    let abi_return_type = self
                        .runtime_abi_registry
                        .as_ref()
                        .and_then(|registry| registry.get(&func_name_for_lookup))
                        .map(|function| function.return_type.as_str());
                    let normalize_i64_boolean =
                        !c_bound_callee && abi_return_type == Some("i64") && ret_type == "i1";
                    let c_declared_ret_ir = if c_bound_callee {
                        let Some(declared) = self.declared_call_return_ir(&func_name_for_lookup)
                        else {
                            self.backend_error = Some(format!(
                                "C ABI call to '{}': نوع الإرجاع المعلن غير متاح",
                                func_name_for_lookup
                            ));
                            return;
                        };
                        if declared == "void" {
                            self.backend_error = Some(format!(
                                "C ABI call to '{}': الدالة void لا يجوز استخدام نتيجتها",
                                func_name_for_lookup
                            ));
                            return;
                        }
                        Some(declared)
                    } else {
                        None
                    };
                    let call_ret_type = if let Some(declared) = &c_declared_ret_ir {
                        declared.as_str()
                    } else if normalize_i64_boolean {
                        "i64"
                    } else {
                        ret_type.as_str()
                    };

                    if let Some((place, block)) = destination {
                        let dest_str = self.place_to_string(place);

                        // M1-ABI-AUTHORITY / A.4: a call whose canonical return
                        // type is void produces no value. Naming it
                        // (`%tmp_N = call void @f`) is invalid LLVM IR
                        // ("instructions returning void cannot have a name"),
                        // and there is nothing to store into the destination.
                        if ret_type == "void" {
                            self.ir_lines.push(format!(
                                "  call void @{}({})",
                                func_str.trim_start_matches('@'),
                                args_str.join(", ")
                            ));

                            for place in &moved_args {
                                self.null_moved_place(place);
                            }

                            self.ir_lines.push(format!("  br label %block_{}", block));
                        } else if let Some(handle_ty) = &boxed_handle_target {
                            let element_ir = self.shahin_type_to_ir(handle_ty);
                            let temp_reg = format!("%tmp_{}", self.next_reg);
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  {} = call i8* @{}({})",
                                temp_reg,
                                func_str.trim_start_matches('@'),
                                args_str.join(", ")
                            ));
                            let handle_reg = format!("%tmp_{}", self.next_reg);
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  {} = bitcast i8* {} to {}*",
                                handle_reg, temp_reg, element_ir
                            ));
                            self.ir_lines.push(format!(
                                "  store {}* {}, {}** {}",
                                element_ir, handle_reg, element_ir, dest_str
                            ));
                            for place in &moved_args {
                                self.null_moved_place(place);
                            }
                            self.ir_lines.push(format!("  br label %block_{}", block));
                        } else if let Some(boxed_ty) = &boxed_read_target {
                            let element_ir = self.shahin_type_to_ir(boxed_ty);
                            let temp_reg = format!("%tmp_{}", self.next_reg);
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  {} = call i8* @{}({})",
                                temp_reg,
                                func_str.trim_start_matches('@'),
                                args_str.join(", ")
                            ));
                            let is_null = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  %{} = icmp eq i8* {}, null", is_null, temp_reg));
                            let tag = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  br i1 %{}, label %aread_zero_{}, label %aread_copy_{}",
                                is_null, tag, tag
                            ));
                            self.ir_lines.push(format!("aread_copy_{}:", tag));
                            let box_ptr = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = bitcast i8* {} to {}*",
                                box_ptr, temp_reg, element_ir
                            ));
                            let value_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = load {}, {}* %{}",
                                value_reg, element_ir, element_ir, box_ptr
                            ));
                            self.ir_lines.push(format!(
                                "  store {} %{}, {}* {}",
                                element_ir, value_reg, element_ir, dest_str
                            ));
                            // The array keeps its box; the binding receives an
                            // independent copy of every owning field.
                            let mut indices = vec![0u32];
                            self.emit_clone_owned_value_inner(
                                &dest_str,
                                &element_ir,
                                boxed_ty,
                                &mut indices,
                            );
                            self.ir_lines
                                .push(format!("  br label %aread_done_{}", tag));
                            self.ir_lines.push(format!("aread_zero_{}:", tag));
                            self.ir_lines.push(format!(
                                "  store {} zeroinitializer, {}* {}",
                                element_ir, element_ir, dest_str
                            ));
                            self.ir_lines
                                .push(format!("  br label %aread_done_{}", tag));
                            self.ir_lines.push(format!("aread_done_{}:", tag));
                            for place in &moved_args {
                                self.null_moved_place(place);
                            }
                            self.ir_lines.push(format!("  br label %block_{}", block));
                        } else {
                            // An indexed read of an ARRAY element hands back the
                            // stored descriptor without a copy. Installing it as-is
                            // would make the destination and the array two owners of
                            // one descriptor. Give the destination an independent
                            // deep copy instead; the array keeps its element.
                            let array_clone_target = if func_str.contains("shahin_array_get")
                                && ret_type == "i8*"
                            {
                                match place {
                                    Place::Local { local, projection } if projection.is_empty() => {
                                        match self.local_shahin_types.get(local).cloned() {
                                            Some(ty @ ShahinType::Array(..)) => {
                                                if !self.type_deep_cloneable(&ty) {
                                                    self.backend_error = Some(format!(
                                                        "indexed read into binding of local \
                                                             {local}: element type has no \
                                                             deep-copy implementation"
                                                    ));
                                                    return;
                                                }
                                                Some(ty)
                                            }
                                            _ => None,
                                        }
                                    }
                                    _ => None,
                                }
                            } else {
                                None
                            };

                            // Use a NEW temporary register for the call result, not the alloca register

                            let temp_reg = format!("%tmp_{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  {} = call {} @{}({})",
                                temp_reg,
                                call_ret_type,
                                func_str.trim_start_matches('@'),
                                args_str.join(", ")
                            ));

                            // F1: a C-bound call result is converted from the
                            // declared C return type to the destination slot by
                            // explicit legal casts (never a bitcast between
                            // integer widths). Pointer<->integer/aggregate
                            // conversions fail closed.
                            let converted_call_reg = if let Some(declared) = &c_declared_ret_ir {
                                if declared == &ret_type {
                                    temp_reg.clone()
                                } else {
                                    let cast = match (
                                        integer_ir_width(declared),
                                        integer_ir_width(&ret_type),
                                    ) {
                                        (Some(from_w), Some(to_w)) if to_w < from_w => {
                                            Some(format!(
                                                "trunc {} {} to {}",
                                                declared, temp_reg, ret_type
                                            ))
                                        }
                                        (Some(from_w), Some(to_w)) if to_w > from_w => {
                                            let op = if declared == "i1" || declared == "i8" {
                                                "zext"
                                            } else {
                                                "sext"
                                            };
                                            Some(format!(
                                                "{} {} {} to {}",
                                                op, declared, temp_reg, ret_type
                                            ))
                                        }
                                        (Some(_), Some(_)) => None,
                                        _ if declared == "double" && ret_type == "float" => {
                                            Some(format!("fptrunc double {} to float", temp_reg))
                                        }
                                        _ if declared == "float" && ret_type == "double" => {
                                            Some(format!("fpext float {} to double", temp_reg))
                                        }
                                        _ if declared == &ret_type => None,
                                        _ => {
                                            self.backend_error = Some(format!(
                                                "C ABI call to '{}': لا يمكن تحويل نتيجة الإرجاع من '{}' إلى نوع الوجهة '{}'",
                                                func_name_for_lookup, declared, ret_type
                                            ));
                                            return;
                                        }
                                    };
                                    match cast {
                                        Some(cast_op) => {
                                            let conv_reg = format!("%tmp_{}", self.next_reg);
                                            self.next_reg += 1;
                                            self.ir_lines
                                                .push(format!("  {} = {}", conv_reg, cast_op));
                                            conv_reg
                                        }
                                        None => temp_reg.clone(),
                                    }
                                }
                            } else {
                                temp_reg.clone()
                            };

                            // A string ELEMENT read is non-destructive: the array
                            // keeps its element, so the destination owns a fresh
                            // duplicate (the struct field-read convention). Without
                            // this the binding's drop and the array's element drop
                            // free the same allocation.
                            let array_read_element_is_string =
                                if func_str.contains("shahin_array_get") {
                                    destination
                                        .as_ref()
                                        .and_then(|(place, _)| match place {
                                            Place::Local { local, projection }
                                                if projection.is_empty() =>
                                            {
                                                self.local_shahin_types.get(local).cloned()
                                            }
                                            _ => self.resolve_projected_field_shahin_type(place),
                                        })
                                        .map_or(false, |ty| matches!(ty, ShahinType::Str))
                                } else {
                                    false
                                };
                            let stored_reg = if func_str.contains("shahin_array_get")
                                && ret_type == "i8*"
                                && array_clone_target.is_none()
                                && array_read_element_is_string
                            {
                                let dup_reg = format!("%{}", self.next_reg);

                                self.next_reg += 1;

                                self.ir_lines.push(format!(
                                    "  {} = call i8* @shahin_strdup(i8* {})",
                                    dup_reg, temp_reg
                                ));

                                dup_reg
                            } else if normalize_i64_boolean {
                                let bool_reg = format!("%tmp_{}", self.next_reg);
                                self.next_reg += 1;
                                self.ir_lines
                                    .push(format!("  {} = icmp ne i64 {}, 0", bool_reg, temp_reg));
                                bool_reg
                            } else {
                                converted_call_reg
                            };

                            // Store the result to the destination alloca

                            // Special case for shahin_char_at - ensure destination is i64*

                            let dest_type = if func_str.contains("shahin_char_at") {
                                "i64"
                            } else if normalize_i64_boolean {
                                "i1"
                            } else {
                                &ret_type
                            };

                            self.ir_lines.push(format!(
                                "  store {} {}, {}* {}",
                                dest_type, stored_reg, dest_type, dest_str
                            ));

                            if let Some(ty) = &array_clone_target {
                                let mut indices = vec![0u32];
                                self.emit_clone_owned_value(&dest_str, "i8*", ty, &mut indices);
                            }

                            for place in &moved_args {
                                self.null_moved_place(place);
                            }

                            self.ir_lines.push(format!("  br label %block_{}", block));
                        }
                    }
                } else {
                    // Void function call

                    self.emit_explicit_array_release_drops(&func_str, args, &args_str);
                    if self.backend_error.is_some() {
                        return;
                    }

                    let discard_ret = if c_bound_callee {
                        match self.declared_call_return_ir(&func_name_for_lookup) {
                            Some(ty) => ty,
                            None => {
                                self.backend_error = Some(format!(
                                    "C ABI call to '{}': نوع الإرجاع المعلن غير متاح",
                                    func_name_for_lookup
                                ));
                                return;
                            }
                        }
                    } else {
                        "void".to_string()
                    };
                    if discard_ret == "void" {
                        self.ir_lines.push(format!(
                            "  call void {}({})",
                            func_str,
                            args_str.join(", ")
                        ));
                    } else {
                        let discard_reg = self.next_reg;
                        self.next_reg += 1;
                        self.ir_lines.push(format!(
                            "  %{} = call {} {}({})",
                            discard_reg,
                            discard_ret,
                            func_str,
                            args_str.join(", ")
                        ));
                    }

                    for place in &moved_args {
                        self.null_moved_place(place);
                    }

                    if let Some((_place, block)) = destination {
                        self.ir_lines.push(format!("  br label %block_{}", block));
                    } else if *target != 0 {
                        // If no destination but there's a target, generate the branch

                        self.ir_lines.push(format!("  br label %block_{}", target));
                    }
                }
            }

            Terminator::Return { value } => {
                // Get the function's return type for consistent returns

                let func_return_type = self.get_current_function_return_type();

                let is_sret = self.current_func_uses_sret;

                // M1-ABI-AUTHORITY / A.4: the canonical return type decides the
                // form of `ret`. A void function must emit `ret void` with no
                // operand, whatever the terminator happens to carry. Rendering
                // `ret void <reg>` or `ret void 0` is not valid LLVM IR, and a
                // value-carrying `Return` in a void function is a canonical-type
                // violation rather than something to paper over here.
                if func_return_type == "void" {
                    self.ir_lines.push("  ret void".to_string());
                } else if let Some(val) = value {
                    // Returning caller memory (a borrowed field view, or a
                    // by-value parameter) would make the caller and this frame
                    // two owners of one allocation. Strings and, through the
                    // deep-copy authority, owned aggregates are duplicated;
                    // every other owning shape still fails closed.
                    if let Operand::Copy(_, p) | Operand::Move(_, p) = val {
                        let caller_owned = self.place_root_is_parameter(p)
                            && self.place_shahin_type(p).map_or(false, |ty| {
                                self.type_needs_null(&ty) && self.has_noncloneable_owned_leaf(&ty)
                            });
                        if self.caller_borrow_locals.contains(&p.local()) || caller_owned {
                            // Deep-copy authority: a non-sret aggregate (an
                            // array handle) with an independent clone is
                            // returned as a fresh owner. `sret` aggregates are
                            // duplicated in place after the store below.
                            if !is_sret {
                                if let Some(ret_reg) = self.caller_owned_array_return_clone_reg(p) {
                                    self.ir_lines
                                        .push(format!("  ret {} {}", func_return_type, ret_reg));
                                    return;
                                }
                                self.backend_error = Some(format!(
                                    "cannot return caller-owned value of local {}: its type has no \
                                     deep-copy implementation (array/enum/optional)",
                                    p.local()
                                ));
                                return;
                            }
                        }
                    }
                    // A string read out of a by-value parameter is CALLER
                    // memory: returning it as-is would make the caller's
                    // binding and the caller's own value two owners of one
                    // allocation. Hand back a duplicate instead.
                    if let Some(ret_reg) =
                        self.borrowed_string_return_reg(val, &func_return_type, is_sret)
                    {
                        self.ir_lines
                            .push(format!("  ret {} {}", func_return_type, ret_reg));
                    } else {
                        // Handle string constant returns: need heap-allocate via shahin_strdup

                        if let Operand::Constant(_, Constant::String(s)) = val {
                            let global_name = format!("@.str.ret.{}", self.global_strings.len());

                            let len = s.len() + 1;

                            self.global_strings.push((global_name.clone(), s.clone()));

                            let ptr_reg = self.next_reg;

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  %{} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                                ptr_reg, len, len, global_name
                            ));

                            let strdup_reg = self.next_reg;

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  %{} = call i8* @shahin_strdup(i8* %{})",
                                strdup_reg, ptr_reg
                            ));

                            if is_sret {
                                self.ir_lines
                                    .push(format!("  store i8* %{}, i8** %sret_ptr", strdup_reg));

                                self.ir_lines.push("  ret void".to_string());
                            } else {
                                self.ir_lines.push(format!("  ret i8* %{}", strdup_reg));
                            }

                            return;
                        }

                        let val_str = self.operand_to_string(val);

                        let ret_type = self.operand_to_type(val);

                        if is_sret {
                            // sret: store the return value through the sret pointer, then ret void

                            match val {
                                Operand::Copy(_, place) | Operand::Move(_, place) => {
                                    let Place::Local {
                                        local, projection, ..
                                    } = place;

                                    if projection.is_empty() {
                                        let load_reg = self.next_reg;

                                        self.next_reg += 1;

                                        self.ir_lines.push(format!(
                                            "  %{} = load {}, {}* %{}",
                                            load_reg, ret_type, ret_type, local
                                        ));

                                        self.ir_lines.push(format!(
                                            "  store {} %{}, {}* %sret_ptr",
                                            ret_type, load_reg, ret_type
                                        ));
                                    } else {
                                        self.ir_lines.push(format!(
                                            "  store {} {}, {}* %sret_ptr",
                                            ret_type, val_str, ret_type
                                        ));
                                    }
                                }

                                Operand::Constant(_, _) => {
                                    self.ir_lines.push(format!(
                                        "  store {} {}, {}* %sret_ptr",
                                        ret_type, val_str, ret_type
                                    ));
                                }
                            }

                            // A by-value aggregate parameter is CALLER memory:
                            // its fields still belong to the caller, who drops them
                            // at scope exit. Writing those owned strings straight
                            // into the sret buffer would alias one allocation into
                            // two owners. Give the returned copy its own duplicates
                            // and leave the parameter untouched. A caller-backed
                            // aggregate the deep-copy authority covers (structs,
                            // including array fields) is duplicated whole; one it
                            // does not cover still fails closed.
                            if let Operand::Copy(_, p) | Operand::Move(_, p) = val {
                                let caller_backed = self.place_root_is_parameter(p)
                                    || self.caller_borrow_locals.contains(&p.local());
                                if caller_backed {
                                    match self.place_shahin_type(p) {
                                        Some(ty) if self.type_deep_cloneable(&ty) => {
                                            let mut sret_indices = vec![0];
                                            self.emit_clone_owned_value(
                                                "%sret_ptr",
                                                &ret_type,
                                                &ty,
                                                &mut sret_indices,
                                            );
                                        }
                                        Some(_) => {
                                            self.backend_error = Some(format!(
                                            "cannot return caller-owned value of local {}: its \
                                             type has no deep-copy implementation \
                                             (array/enum/optional)",
                                            p.local()
                                        ));
                                            return;
                                        }
                                        None => {}
                                    }
                                } else if let Some(shahin_ty) = self.borrowed_owned_aggregate(p) {
                                    let mut sret_indices = vec![0];
                                    self.clone_owned_strings_in_place(
                                        "%sret_ptr",
                                        &ret_type,
                                        &shahin_ty,
                                        &mut sret_indices,
                                    );
                                }
                            }

                            self.ir_lines.push("  ret void".to_string());
                        } else {
                            // Normal (non-sret) return

                            match val {
                                Operand::Copy(_, place) | Operand::Move(_, place) => {
                                    let Place::Local {
                                        local, projection, ..
                                    } = place;

                                    if projection.is_empty() {
                                        let load_reg = self.next_reg;

                                        self.next_reg += 1;

                                        // Special case: if ret_type is i8* but func_return_type is i64, load as i64

                                        // This handles the shahin_char_at type mismatch

                                        let (actual_load_type, actual_load_reg) =
                                            if ret_type == "i8*" && func_return_type == "i64" {
                                                self.ir_lines.push(format!(
                                                    "  %{} = load i64, i64* %{}",
                                                    load_reg, local
                                                ));

                                                ("i64", format!("%{}", load_reg))
                                            } else {
                                                self.ir_lines.push(format!(
                                                    "  %{} = load {}, {}* %{}",
                                                    load_reg, ret_type, ret_type, local
                                                ));

                                                (ret_type.as_str(), format!("%{}", load_reg))
                                            };

                                        // Extend/truncate if return type differs from source type

                                        let final_reg = if actual_load_type != func_return_type {
                                            let cast_reg = self.next_reg;

                                            self.next_reg += 1;

                                            if actual_load_type == "i32"
                                                && func_return_type == "i64"
                                            {
                                                // A widening `عدد32` -> `عدد`
                                                // must sign-extend: the value is
                                                // signed, so `zext` reported
                                                // -1 as 4294967295.
                                                let op = integer_widen_op(actual_load_type);
                                                self.ir_lines.push(format!(
                                                    "  %{} = {} {} {} to i64",
                                                    cast_reg, op, actual_load_type, actual_load_reg
                                                ));

                                                format!("%{}", cast_reg)
                                            } else if actual_load_type == "i64"
                                                && func_return_type == "i32"
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = trunc i64 {} to i32",
                                                    cast_reg, actual_load_reg
                                                ));

                                                format!("%{}", cast_reg)
                                            } else if actual_load_type.starts_with('{')
                                                && func_return_type != "void"
                                            {
                                                // Struct return but function expects scalar - extract field 0

                                                self.ir_lines.push(format!(
                                                "  %{} = getelementptr {}, {}* %{}, i32 0, i32 0",
                                                cast_reg, ret_type, ret_type, local
                                            ));

                                                let load_field = self.next_reg;

                                                self.next_reg += 1;

                                                self.ir_lines.push(format!(
                                                    "  %{} = load {}, {}* %{}",
                                                    load_field,
                                                    func_return_type,
                                                    func_return_type,
                                                    cast_reg
                                                ));

                                                format!("%{}", load_field)
                                            } else if let (Some(from), Some(to)) = (
                                                integer_ir_width(actual_load_type),
                                                integer_ir_width(&func_return_type),
                                            ) {
                                                // #53: `ret i1 %x` where the local's
                                                // slot is `i64` (a comparison
                                                // chain's value returned as a
                                                // boolean) — an integer width
                                                // change is `trunc`/`sext`, never a
                                                // raw `ret` of the loaded slot.
                                                let op = if to < from {
                                                    "trunc"
                                                } else {
                                                    integer_widen_op(actual_load_type)
                                                };
                                                self.ir_lines.push(format!(
                                                    "  %{} = {} {} {} to {}",
                                                    cast_reg,
                                                    op,
                                                    actual_load_type,
                                                    actual_load_reg,
                                                    func_return_type
                                                ));
                                                format!("%{}", cast_reg)
                                            } else if ret_type != "void"
                                                && func_return_type.starts_with('{')
                                            {
                                                // Scalar return but function expects struct

                                                // Allocate a temporary struct, store the scalar to field 0, then load the struct

                                                let tmp_struct = self.next_reg;

                                                self.next_reg += 1;

                                                self.ir_lines.push(format!(
                                                    "  %{} = alloca {}, align 8",
                                                    tmp_struct, func_return_type
                                                ));

                                                let gep_reg = self.next_reg;

                                                self.next_reg += 1;

                                                self.ir_lines.push(format!(
                                                "  %{} = getelementptr {}, {}* %{}, i32 0, i32 0",
                                                gep_reg,
                                                func_return_type,
                                                func_return_type,
                                                tmp_struct
                                            ));

                                                self.ir_lines.push(format!(
                                                    "  store {} %{}, {}* %{}",
                                                    ret_type, load_reg, ret_type, gep_reg
                                                ));

                                                let struct_reg = self.next_reg;

                                                self.next_reg += 1;

                                                self.ir_lines.push(format!(
                                                    "  %{} = load {}, {}* %{}",
                                                    struct_reg,
                                                    func_return_type,
                                                    func_return_type,
                                                    tmp_struct
                                                ));

                                                format!("%{}", struct_reg)
                                            } else if (actual_load_type == "i64"
                                                || actual_load_type == "i32")
                                                && func_return_type == "i8*"
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = inttoptr {} {} to {}",
                                                    cast_reg,
                                                    actual_load_type,
                                                    actual_load_reg,
                                                    func_return_type
                                                ));

                                                format!("%{}", cast_reg)
                                            } else if actual_load_type == "i8*"
                                                && (func_return_type == "i64"
                                                    || func_return_type == "i32")
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = ptrtoint {} {} to {}",
                                                    cast_reg,
                                                    actual_load_type,
                                                    actual_load_reg,
                                                    func_return_type
                                                ));

                                                format!("%{}", cast_reg)
                                            } else {
                                                format!("%{}", load_reg)
                                            }
                                        } else {
                                            format!("%{}", load_reg)
                                        };

                                        self.ir_lines.push(format!(
                                            "  ret {} {}",
                                            func_return_type, final_reg
                                        ));
                                    } else {
                                        if ret_type != func_return_type {
                                            let cast_reg = self.next_reg;

                                            self.next_reg += 1;

                                            if (ret_type == "i64" || ret_type == "i32")
                                                && func_return_type == "i8*"
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = inttoptr {} {} to {}",
                                                    cast_reg, ret_type, val_str, func_return_type
                                                ));
                                            } else if ret_type == "i8*"
                                                && (func_return_type == "i64"
                                                    || func_return_type == "i32")
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = ptrtoint {} {} to {}",
                                                    cast_reg, ret_type, val_str, func_return_type
                                                ));
                                            } else if ret_type == "i32" && func_return_type == "i64"
                                            {
                                                self.ir_lines.push(format!(
                                                    "  %{} = sext i32 {} to i64",
                                                    cast_reg, val_str
                                                ));
                                            } else if let (Some(from), Some(to)) = (
                                                integer_ir_width(&ret_type),
                                                integer_ir_width(&func_return_type),
                                            ) {
                                                // AO-RET-CAST-INT-01: an integer
                                                // returned at a narrower/wider
                                                // integer type is a truncation or
                                                // a sign extension, never a bitcast —
                                                // `bitcast i64 1 to i1` is rejected
                                                // by `llc` ("invalid cast opcode for
                                                // cast from 'i64' to 'i1'"), which
                                                // is how a `-> منطقي` function whose
                                                // `رجع 1` is a literal failed to
                                                // build on the arena route.
                                                let op = if to < from {
                                                    "trunc"
                                                } else {
                                                    integer_widen_op(&ret_type)
                                                };
                                                self.ir_lines.push(format!(
                                                    "  %{} = {} {} {} to {}",
                                                    cast_reg,
                                                    op,
                                                    ret_type,
                                                    val_str,
                                                    func_return_type
                                                ));
                                            } else {
                                                self.ir_lines.push(format!(
                                                    "  %{} = bitcast {} {} to {}",
                                                    cast_reg, ret_type, val_str, func_return_type
                                                ));
                                            }

                                            self.ir_lines.push(format!(
                                                "  ret {} %{}",
                                                func_return_type, cast_reg
                                            ));
                                        } else {
                                            self.ir_lines.push(format!(
                                                "  ret {} {}",
                                                func_return_type, val_str
                                            ));
                                        }
                                    }
                                }

                                Operand::Constant(_, _) => {
                                    if ret_type != func_return_type {
                                        let cast_reg = self.next_reg;

                                        self.next_reg += 1;

                                        if (ret_type == "i64" || ret_type == "i32")
                                            && func_return_type == "i8*"
                                        {
                                            self.ir_lines.push(format!(
                                                "  %{} = inttoptr {} {} to {}",
                                                cast_reg, ret_type, val_str, func_return_type
                                            ));
                                        } else if ret_type == "i8*"
                                            && (func_return_type == "i64"
                                                || func_return_type == "i32")
                                        {
                                            self.ir_lines.push(format!(
                                                "  %{} = ptrtoint {} {} to {}",
                                                cast_reg, ret_type, val_str, func_return_type
                                            ));
                                        } else if ret_type == "i32" && func_return_type == "i64" {
                                            self.ir_lines.push(format!(
                                                "  %{} = sext i32 {} to i64",
                                                cast_reg, val_str
                                            ));
                                        } else if let (Some(from), Some(to)) = (
                                            integer_ir_width(&ret_type),
                                            integer_ir_width(&func_return_type),
                                        ) {
                                            // AO-RET-CAST-INT-01: integer
                                            // narrowing/widening is `trunc`/`sext`;
                                            // `bitcast` between two integer widths
                                            // is not a legal LLVM cast.
                                            let op = if to < from {
                                                "trunc"
                                            } else {
                                                integer_widen_op(&ret_type)
                                            };
                                            self.ir_lines.push(format!(
                                                "  %{} = {} {} {} to {}",
                                                cast_reg, op, ret_type, val_str, func_return_type
                                            ));
                                        } else {
                                            self.ir_lines.push(format!(
                                                "  %{} = bitcast {} {} to {}",
                                                cast_reg, ret_type, val_str, func_return_type
                                            ));
                                        }

                                        self.ir_lines.push(format!(
                                            "  ret {} %{}",
                                            func_return_type, cast_reg
                                        ));
                                    } else {
                                        self.ir_lines.push(format!(
                                            "  ret {} {}",
                                            func_return_type, val_str
                                        ));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    if is_sret {
                        self.ir_lines.push("  ret void".to_string());
                    } else {
                        // Void return - use function's return type. The zero
                        // literal must match that type: `ret i8* 0` is not
                        // valid LLVM IR (llc: "integer constant must have
                        // integer type"), and a function whose body ends in a
                        // value-producing call is registered with the call's
                        // type even when the source declares no `->`.
                        let zero = if func_return_type.ends_with('*') {
                            "null".to_string()
                        } else if func_return_type == "i1" {
                            "false".to_string()
                        } else if func_return_type == "float" || func_return_type == "double" {
                            "0.0".to_string()
                        } else if func_return_type.starts_with('{') {
                            "zeroinitializer".to_string()
                        } else {
                            "0".to_string()
                        };
                        self.ir_lines
                            .push(format!("  ret {} {}", func_return_type, zero));
                    }
                }
            }

            Terminator::DropAndContinue(_place, target) => {
                self.ir_lines
                    .push(format!("  ; drop and continue to block_{}", target));
            }

            Terminator::Unreachable => {
                self.ir_lines.push("  unreachable".to_string());
            }

            Terminator::Throw {
                value,

                catch_block: _,

                cleanup_block,

                catch_local_id,
            } => {
                // Store the thrown value into the catch variable's alloca

                // This is how the catch block receives the exception value

                let catch_type = self
                    .local_types
                    .get(&catch_local_id)
                    .cloned()
                    .unwrap_or_else(|| "i8*".to_string());

                match value {
                    Operand::Constant(_, Constant::String(s)) => {
                        // String constant — need to heap-allocate via strdup

                        let global_name = format!("@.str.{}", self.global_strings.len());

                        let len = s.len() + 1;

                        self.global_strings.push((global_name.clone(), s.clone()));

                        let ptr_var = format!("%throw_ptr_{}", self.ir_lines.len());

                        self.ir_lines.push(format!(
                            "  {} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                            ptr_var, len, len, global_name
                        ));

                        let heap_var = format!("%throw_heap_{}", self.ir_lines.len());

                        self.ir_lines.push(format!(
                            "  {} = call i8* @shahin_strdup(i8* {})",
                            heap_var, ptr_var
                        ));

                        self.ir_lines.push(format!(
                            "  store i8* {}, i8** %{}",
                            heap_var, catch_local_id
                        ));
                    }

                    Operand::Constant(_, c) => {
                        // Non-string constant — store directly

                        let const_str = self.constant_to_string(c);

                        self.ir_lines.push(format!(
                            "  store {} {}, {}* %{}",
                            catch_type, const_str, catch_type, catch_local_id
                        ));
                    }

                    Operand::Copy(_, place) | Operand::Move(_, place) => {
                        // Local — load from source alloca then store to catch variable

                        let load_reg = self.next_reg;

                        self.next_reg += 1;

                        let src_type = self
                            .local_types
                            .get(&place.local())
                            .cloned()
                            .unwrap_or_else(|| "i8*".to_string());

                        let src_str = self.place_to_string(place);

                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* {}",
                            load_reg, src_type, src_type, src_str
                        ));

                        self.ir_lines.push(format!(
                            "  store {} %{}, {}* %{}",
                            catch_type, load_reg, catch_type, catch_local_id
                        ));
                    }
                }

                // Jump to cleanup block for stack unwinding

                self.ir_lines.push(format!(
                    "  ; throw to cleanup_{} (value stored in %{})",
                    cleanup_block, catch_local_id
                ));

                self.ir_lines
                    .push(format!("  br label %block_{}", cleanup_block));
            }

            // الأنماط الجديدة للـ Terminators المتقدمة
            Terminator::TailCall { func, args } => {
                // Tail call — استدعاء مع إرجاع مباشر

                let func_str = self.operand_to_string(func);

                let args_str: Vec<String> =
                    args.iter().map(|a| self.operand_to_string(a)).collect();

                self.ir_lines.push(format!(
                    "  ; tail call {}({})",
                    func_str,
                    args_str.join(", ")
                ));

                self.ir_lines
                    .push("  ret i64 0 ; tail call returns directly".to_string());
            }

            Terminator::Yield {
                value,

                resume,

                drop: _,
            } => {
                // Yield — إرجاع القيمة وحفظ نقطة الاستئناف

                let val_str = self.operand_to_string(value);

                self.ir_lines.push(format!(
                    "  ; yield value: {}, resume at block_{}",
                    val_str, resume
                ));

                self.ir_lines.push(format!("  br label %block_{}", resume));
            }

            Terminator::InlineAsm {
                template,

                target,

                unwind,
                ..
            } => {
                // Inline assembly — تمرير مباشرة

                self.ir_lines.push(format!("  ; inline asm: {}", template));

                self.ir_lines.push(format!("  br label %block_{}", target));

                if let Some(u) = unwind {
                    self.ir_lines.push(format!("  ; unwind to block_{}", u));
                }
            }

            Terminator::CoroutineDrop {
                continue_target, ..
            } => {
                // Coroutine drop — إسقاط واستمرار

                self.ir_lines.push("; coroutine drop".to_string());

                self.ir_lines
                    .push(format!("  br label %block_{}", continue_target));
            }

            Terminator::Break { target } => {
                self.ir_lines.push(format!("  br label %block_{}", target));
            }

            Terminator::Continue { target } => {
                self.ir_lines.push(format!("  br label %block_{}", target));
            }
        }
    }

    /// Convert Place to string

    fn place_to_string(&self, place: &Place) -> String {
        match place {
            Place::Local {
                local, projection, ..
            } => {
                if projection.is_empty() {
                    format!("%{}", local)
                } else {
                    format!("%{}.{:?}", local, projection)
                }
            }
        }
    }

    /// Resolve the LLVM type of a field reached through a pure `Field`
    /// projection on a base local, if the base local's Shahin type is a
    /// struct with enough fields. Returns `None` for anything unsupported.
    fn resolve_projected_field_ir_type(&self, place: &Place) -> Option<String> {
        self.resolve_projected_field_shahin_type(place)
            .map(|ty| self.shahin_type_to_ir(&ty))
    }

    /// Resolve the Shahin type reached by a pure field projection.
    fn resolve_projected_field_shahin_type(&self, place: &Place) -> Option<ShahinType> {
        let Place::Local {
            local, projection, ..
        } = place;
        let (mut shahin_ty, projections) = if matches!(projection.first(), Some(Projection::Deref))
        {
            let pointee = match self.local_shahin_types.get(local)? {
                ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => (**inner).clone(),
                _ => return None,
            };
            (pointee, &projection[1..])
        } else {
            (
                self.local_shahin_types.get(local).cloned()?,
                projection.as_slice(),
            )
        };
        if projections.is_empty()
            || !projections
                .iter()
                .all(|p| matches!(p, Projection::Field(_)))
        {
            return None;
        }
        for proj in projections {
            if let Projection::Field(idx) = proj {
                // unwrap pointer/ref
                let pointee = match &shahin_ty {
                    ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) => {
                        Some((**inner).clone())
                    }
                    _ => None,
                };
                if let Some(pointee) = pointee {
                    shahin_ty = pointee;
                }
                let field_ty = match &shahin_ty {
                    ShahinType::Struct(_name, fields) => {
                        fields.get(*idx as usize).map(|(_, ty)| ty.clone())?
                    }
                    _ => return None,
                };
                shahin_ty = field_ty;
            } else {
                return None;
            }
        }
        Some(shahin_ty)
    }

    /// Convert Operand to string for pointer context (converts "0" to "null" for LLVM)

    fn operand_to_ptr_string(&mut self, operand: &Operand) -> String {
        let s = self.operand_to_string(operand);

        if s == "0" {
            "null".to_string()
        } else {
            s
        }
    }

    /// Convert Operand to string

    fn operand_to_string(&mut self, operand: &Operand) -> String {
        match operand {
            Operand::Copy(_, place) | Operand::Move(_, place) => {
                // Materialize a supported projected field place (e.g. `s.field`)
                // as a real LLVM value instead of stringifying the projection.
                if !place.projection().is_empty() {
                    let field_projection =
                        if matches!(place.projection().first(), Some(Projection::Deref)) {
                            &place.projection()[1..]
                        } else {
                            place.projection()
                        };
                    if !field_projection.is_empty()
                        && field_projection
                            .iter()
                            .all(|p| matches!(p, Projection::Field(_)))
                    {
                        if let Some((field_ptr, field_ty)) = self.emit_field_address(place) {
                            let load_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines.push(format!(
                                "  %{} = load {}, {}* {}",
                                load_reg, field_ty, field_ty, field_ptr
                            ));
                            return format!("%{}", load_reg);
                        }
                    }
                    self.backend_error = Some(format!(
                        "unsupported projected operand: cannot materialize projection {:?} on local {}",
                        place.projection(),
                        place.local()
                    ));
                    return String::new();
                }
                self.place_to_string(place)
            }

            Operand::Constant(_, Constant::String(s)) => {
                let global_name = format!("@.str.{}", self.global_strings.len());

                let len = s.len() + 1;

                self.global_strings.push((global_name.clone(), s.clone()));

                let ptr_reg = format!("%{}", self.next_reg);

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  {} = getelementptr inbounds [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                    ptr_reg, len, len, global_name
                ));

                ptr_reg
            }

            Operand::Constant(_, c) => self.constant_to_string(c),
        }
    }

    /// Convert Operand to type string

    fn operand_to_type(&self, operand: &Operand) -> String {
        match operand {
            Operand::Copy(_, place) | Operand::Move(_, place) => {
                let field_projection =
                    if matches!(place.projection().first(), Some(Projection::Deref)) {
                        &place.projection()[1..]
                    } else {
                        place.projection()
                    };
                if !field_projection.is_empty()
                    && field_projection
                        .iter()
                        .all(|p| matches!(p, Projection::Field(_)))
                {
                    if let Some(ty) = self.resolve_projected_field_ir_type(place) {
                        return ty;
                    }
                }
                let local_id = place.local();
                self.local_types
                    .get(&local_id)
                    .cloned()
                    .unwrap_or_else(|| "i64".to_string())
            }

            Operand::Constant(_, c) => match c {
                Constant::Int(_) => "i64".to_string(), // Keep consistent with ast_to_mir treating numbers as i64

                Constant::Float(_) => "double".to_string(),

                Constant::Bool(_) => "i1".to_string(),

                Constant::Char(_) => "i64".to_string(),

                Constant::String(_) => "i8*".to_string(),
            },
        }
    }

    /// Convert Constant to string

    fn constant_to_string(&self, constant: &Constant) -> String {
        match constant {
            Constant::Int(n) => n.to_string(),

            Constant::Float(f) => {
                let s = format!("{:?}", f);

                if !s.contains('.') && !s.contains('e') && !s.contains('E') {
                    format!("{}.0", s)
                } else {
                    s
                }
            }

            Constant::Bool(b) => if *b { "1" } else { "0" }.to_string(),

            Constant::Char(c) => (*c as i64).to_string(),

            Constant::String(s) => format!("c\"{}\"", s),
        }
    }

    /// Ensure a string constant value is a proper i8* via global + GEP.

    /// If `val` is an inline c"..." constant, creates a global and emits GEP to get i8*.

    /// If `val` is already a register (%N), returns it as-is.

    fn ensure_i8ptr(&mut self, val: &str, typ: &str) -> String {
        if typ == "i8*" && val.starts_with("c\"") {
            let global_name = format!("@.str.{}", self.global_strings.len());

            let s = val
                .trim_start_matches("c\"")
                .trim_end_matches('"')
                .to_string();

            let len = s.len() + 1;

            self.global_strings.push((global_name.clone(), s));

            let ptr_reg = format!("%{}", self.next_reg);

            self.next_reg += 1;

            self.ir_lines.push(format!(
                "  {} = getelementptr inbounds [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                ptr_reg, len, len, global_name
            ));

            ptr_reg
        } else {
            val.to_string()
        }
    }

    /// Resolve a TypeId to ShahinType — arena only (canonical source).

    fn resolve_shahin_type(&self, ty: TypeId) -> Option<ShahinType> {
        self.type_arena.type_id_to_shahin_type_opt(ty)
    }

    /// Fill `local_shahin_types` for every local of every function.
    ///
    /// `local_shahin_types` is read (by `Rvalue::Dereference`, `Rvalue::Cast`, …)
    /// through `&self` while the emitter holds `&mut self`, so it cannot be
    /// resolved lazily. Resolving it up front also covers the locals that
    /// `generate_function_ir` does not visit when generation stops early on a
    /// backend error: those keep their semantic type instead of losing it.
    fn prime_local_shahin_types(&mut self, functions: &[MirFunction]) {
        let (types, pool) = self.type_arena.legacy_type_snapshot();
        // Non-fatal information about locals the arena cannot describe: the
        // backend still emits them with the legacy width, and callers that treat
        // the arena as authoritative opt into the hard check.
        self.unresolved_local_types = 0;
        let mut unresolved: Vec<(usize, usize)> = Vec::new();
        for f in functions {
            for (idx, local) in f.locals.iter().enumerate() {
                match types.get(local.ty.0) {
                    Some(ty) => {
                        self.local_shahin_types.insert(idx, ty.clone());
                    }
                    None => unresolved.push((idx, local.ty.0)),
                }
            }
        }
        // A TypeId that is neither in the table nor has an interned name can
        // never resolve, so no later pass can change the answer: fail the
        // backend instead of emitting a guessed representation.
        // Such a local must not lose its representation: an unresolvable type
        // can only be emitted as the legacy default width, so record the gap
        // and leave generation to proceed (the caller already reports it).
        self.unresolved_local_types = unresolved.len();
        if let Some((local, id)) = unresolved.iter().find(|(_, id)| *id >= pool.len()) {
            if self.require_resolved_local_types {
                self.backend_error = Some(format!(
                    "M1-ABI-AUTHORITY: local {} carries TypeId {} outside the semantic arena ({} \
                     types, {} interned names); refusing to guess its representation",
                    local,
                    id,
                    types.len(),
                    pool.len()
                ));
            }
        }
    }

    /// Convert MIR type to IR type string

    fn mir_type_to_ir(&self, ty: TypeId) -> String {
        if let Some(shahin_type) = self.resolve_shahin_type(ty) {
            return self.shahin_type_to_ir(&shahin_type);
        }

        // Fallback to simple mapping for primitive types

        match ty.0 {
            0 => "i32".to_string(), // void

            1 => "float".to_string(), // float

            2 => "i64".to_string(), // char (consistent with runtime.c)

            3 => "i64".to_string(), // number

            _ => "i32".to_string(),
        }
    }

    /// Get proper alignment for a type

    fn get_alignment(&self, ty: &TypeId) -> u32 {
        // Try to look up the type via arena (canonical source)

        if let Some(shahin_type) = self.resolve_shahin_type(*ty) {
            return self.shahin_type_alignment(&shahin_type);
        }

        // Fallback alignment based on TypeId

        match ty.0 {
            0 => 4, // i32 -> 4

            1 => 4, // float -> 4

            2 => 1, // i8 -> 1

            3 => 8, // i64 -> 8

            _ => 4,
        }
    }

    /// Get alignment for a ShahinType

    fn shahin_type_alignment(&self, ty: &ShahinType) -> u32 {
        match ty {
            ShahinType::Number | ShahinType::Int64 | ShahinType::Float64 => 8,

            ShahinType::Int32 | ShahinType::Float32 | ShahinType::Float => 4,

            ShahinType::Boolean | ShahinType::Char | ShahinType::Byte => 1,

            ShahinType::Str => 8,

            ShahinType::Pointer(_) | ShahinType::Ref(_, _) => 8,

            ShahinType::Array(..) => 8,

            ShahinType::Optional(_) => 8,

            ShahinType::Struct(name, _) => {
                // For structs, check if we have size info

                8 // default
            }

            _ => 8,
        }
    }

    /// Convert binary operator to string

    fn binary_op_to_string(&self, op: &BinaryOp) -> String {
        match op {
            BinaryOp::Add => "add".to_string(),

            BinaryOp::Sub => "sub".to_string(),

            BinaryOp::Mul => "mul".to_string(),

            BinaryOp::Div => "sdiv".to_string(),

            BinaryOp::Mod => "srem".to_string(),

            BinaryOp::And => "and".to_string(),

            BinaryOp::Or => "or".to_string(),

            BinaryOp::Xor => "xor".to_string(),

            BinaryOp::Shl => "shl".to_string(),

            // AO-POST-AUDIT-02 O-1: arithmetic right shift (sign-preserving),
            // matching constant folding and canonicalization.
            BinaryOp::Shr => "ashr".to_string(),

            BinaryOp::Eq => "icmp eq".to_string(),

            BinaryOp::Ne => "icmp ne".to_string(),

            BinaryOp::Lt => "icmp slt".to_string(),

            BinaryOp::Le => "icmp sle".to_string(),

            BinaryOp::Gt => "icmp sgt".to_string(),

            BinaryOp::Ge => "icmp sge".to_string(),
        }
    }

    /// AO-POST-AUDIT-02 O-2: emit a runtime guard that traps when `amount` is
    /// outside [0, 63], so the following `shl`/`ashr` never sees an out-of-range
    /// amount (which is LLVM poison). Valid amounts fall through to the
    /// `shift_ok_*` block where the shift is emitted.

    fn emit_shift_amount_guard(&mut self, amount: &str, ty: &str) {
        let lo_reg = self.next_reg;

        self.next_reg += 1;

        let hi_reg = self.next_reg;

        self.next_reg += 1;

        let bad_reg = self.next_reg;

        self.next_reg += 1;

        let label_id = self.next_reg;

        self.next_reg += 1;

        self.ir_lines
            .push(format!("  %{} = icmp slt {} {}, 0", lo_reg, ty, amount));

        self.ir_lines
            .push(format!("  %{} = icmp uge {} {}, 64", hi_reg, ty, amount));

        self.ir_lines
            .push(format!("  %{} = or i1 %{}, %{}", bad_reg, lo_reg, hi_reg));

        self.ir_lines.push(format!(
            "  br i1 %{}, label %shift_trap_{}, label %shift_ok_{}",
            bad_reg, label_id, label_id
        ));

        self.ir_lines.push(format!("shift_trap_{}:", label_id));

        self.ir_lines.push("  call void @llvm.trap()".to_string());

        self.ir_lines.push("  unreachable".to_string());

        self.ir_lines.push(format!("shift_ok_{}:", label_id));
    }
}

/// Generate IR from MIR functions

/// The bridge imports any type_context types into the arena before IR generation,

/// ensuring the arena has complete type information.

pub fn generate_ir_from_mir(
    functions: &[MirFunction],

    module_name: &str,

    type_arena: &mut SemanticArena,

    function_return_types: &HashMap<String, ShahinType>,
) -> Result<String, String> {
    let mut converter = MirToIr::new(module_name, &*type_arena);
    converter.function_return_types = function_return_types.clone();
    converter.generate_ir(functions)
}

/// Generate IR from MIR functions with Runtime ABI verification (P1)

pub fn generate_ir_from_mir_with_abi(
    functions: &[MirFunction],

    module_name: &str,

    type_arena: &mut SemanticArena,

    function_return_types: &HashMap<String, ShahinType>,

    abi_registry: &RuntimeAbiRegistry,
) -> Result<String, String> {
    let mut converter =
        MirToIr::new(module_name, &*type_arena).with_runtime_abi_registry(abi_registry);

    converter.function_return_types = function_return_types.clone();

    converter.generate_ir(functions)
}

#[cfg(test)]

mod tests {

    use super::*;

    #[test]

    fn test_mir_to_ir_creation() {
        let arena = SemanticArena::new();

        let converter = MirToIr::new("test", &arena);

        assert_eq!(converter.module_name, "test");
    }

    #[test]

    fn test_generate_ir_empty() {
        let arena = SemanticArena::new();

        let mut converter = MirToIr::new("test", &arena);

        let ir = converter.generate_ir(&[]).expect("IR generation failed");

        assert!(ir.contains("test"));
    }

    #[test]

    fn test_generate_ir_simple_function() {
        let mut arena = SemanticArena::new();

        // M1-ABI-AUTHORITY: a MirFunction must carry its canonical return type;
        // codegen refuses to guess. This fixture yields no value, so Void.
        let void_tid = arena.intern_shahin_type(&ShahinType::Void);

        let mut converter = MirToIr::new("test", &arena);

        let mut func = MirFunction::new();

        func.name = Some("test_func".to_string());

        func.return_type = Some(void_tid);

        func.add_local(TypeId(0), Mutability::Immutable, Some("x".to_string()));

        let ir = converter
            .generate_ir(&[func])
            .expect("IR generation failed");

        eprintln!("Generated IR:\n{}", ir);

        // Check for module name and local variable allocation

        assert!(ir.contains("test"));

        assert!(ir.contains("%0"));
    }

    #[test]
    fn integer_to_pointer_cast_emits_typed_llvm_instruction() {
        let mut arena = SemanticArena::new();
        let number = arena.intern_shahin_type(&ShahinType::Number);
        let pointer = arena.intern_shahin_type(&ShahinType::Pointer(Box::new(ShahinType::Number)));
        let void = arena.intern_shahin_type(&ShahinType::Void);

        let mut function = MirFunction::new();
        function.name = Some("cast_integer_to_pointer".to_string());
        function.return_type = Some(void);
        let local = function.add_local(pointer, Mutability::Immutable, Some("p".to_string()));
        let block = function.add_block();
        function
            .block_mut(block)
            .push_instruction(Instruction::Assign(
                Place::Local {
                    local,
                    projection: vec![],
                },
                Rvalue::Cast(
                    pointer,
                    Operand::Constant(number, Constant::Int(1)),
                    pointer,
                ),
            ));
        function.block_mut(block).terminator = Terminator::Return { value: None };

        let ir = MirToIr::new("cast", &arena)
            .generate_ir(&[function])
            .expect("valid integer-to-pointer cast should generate IR");
        assert!(ir.contains("inttoptr i64 1 to i64*"), "{ir}");
    }

    /// #53 — a chain of `أو`/`و` over COMPARISONS.
    ///
    /// `compiler/combined.sha:239` is `ح == 32 أو ح == 9 أو ح == 10 أو ح == 13`.
    /// Each comparison is stored in an `i64` slot, so the MIR chain is
    /// `Or(i64_slot, i1_slot)`; the emitter printed `or i64 %a, %b` with `%b: i1`
    /// and llc refused the module (`'%19' defined with type 'i1' but expected
    /// 'i64'`), which is the G3 `CODEGEN-LLC` row. Every `or`/`and` this emitter
    /// writes must have both operands of ONE type.
    #[test]
    fn boolean_chain_emits_single_typed_or_and() {
        // Fixture parity note: this MIR reproduces the shape the emitter must
        // handle (`Or` whose operands are comparison results / i1 slots). The
        // shape it came from in the wild is compiled end-to-end by
        // `check_combined.rs`, which is the real gate for #53.
        let mut arena = SemanticArena::new();
        let number = arena.intern_shahin_type(&ShahinType::Number);
        let void = arena.intern_shahin_type(&ShahinType::Void);

        let mut function = MirFunction::new();
        function.name = Some("chain".to_string());
        function.return_type = Some(void);
        let h = function.add_local(number, Mutability::Immutable, Some("h".to_string()));
        let a = function.add_local(number, Mutability::Immutable, Some("a".to_string()));
        let b = function.add_local(number, Mutability::Immutable, Some("b".to_string()));
        let block = function.add_block();
        fn slot(local: LocalId) -> Place {
            Place::Local {
                local,
                projection: vec![],
            }
        }
        fn cmp(h: LocalId, number: TypeId, v: i64) -> Rvalue {
            Rvalue::BinaryOp(
                number,
                BinaryOp::Eq,
                Operand::Copy(number, slot(h)),
                Operand::Constant(number, Constant::Int(v)),
            )
        }
        fn push(function: &mut MirFunction, block: BlockId, place: LocalId, rvalue: Rvalue) {
            function
                .block_mut(block)
                .push_instruction(Instruction::Assign(slot(place), rvalue));
        }
        // a = (h == 32); b = a || a
        push(&mut function, block, a, cmp(h, number, 32));
        push(
            &mut function,
            block,
            b,
            Rvalue::BinaryOp(
                number,
                BinaryOp::Or,
                Operand::Copy(number, slot(a)),
                Operand::Copy(number, slot(a)),
            ),
        );
        // c = d || b where d = (h == 13): the corpus shape
        // (`ح == 32 أو ح == 9 أو ح == 10 أو ح == 13`), whose RHS is a fresh
        // comparison result — the mixed-domain operand llc rejected.
        let third = function.add_local(number, Mutability::Immutable, Some("c".to_string()));
        let d = function.add_local(number, Mutability::Immutable, Some("d".to_string()));
        push(&mut function, block, d, cmp(h, number, 13));
        push(
            &mut function,
            block,
            third,
            Rvalue::BinaryOp(
                number,
                BinaryOp::Or,
                Operand::Copy(number, slot(d)),
                Operand::Copy(number, slot(b)),
            ),
        );
        function.block_mut(block).terminator = Terminator::Return { value: None };

        let ir = MirToIr::new("chain", &arena)
            .generate_ir(&[function])
            .expect("a boolean chain must generate IR");

        // Every `or`/`and` line must name ONE type, and no operand register of
        // the module may be an `i1` feeding an integer-width `or`.
        let mut checked = 0;
        for line in ir.lines() {
            let trimmed = line.trim_start();
            let body = trimmed
                .split_once('=')
                .map(|(_, b)| b.trim())
                .unwrap_or(trimmed);
            let is_boolean = body.starts_with("or i1 ")
                || body.starts_with("or i64 ")
                || body.starts_with("and i1 ")
                || body.starts_with("and i64 ");
            if is_boolean {
                checked += 1;
            }
            if body.starts_with("or i64 ") || body.starts_with("and i64 ") {
                assert!(
                    !line.contains("i1 %") && !line.contains("i1*"),
                    "an i1 operand was fed to an i64 `or`/`and`: {line}"
                );
            }
        }
        assert!(checked > 0, "the chain emitted no or/and at all:\n{ir}");
        // The result is stored in the local's own (i64) slot, never as i1.
        assert!(
            !ir.contains("store i1"),
            "a boolean chain stored an i1 into an i64 slot:\n{ir}"
        );
    }

    #[test]
    fn pointer_to_integer_cast_emits_typed_llvm_instruction() {
        let mut arena = SemanticArena::new();
        let number = arena.intern_shahin_type(&ShahinType::Number);
        let pointer = arena.intern_shahin_type(&ShahinType::Pointer(Box::new(ShahinType::Number)));
        let void = arena.intern_shahin_type(&ShahinType::Void);

        let mut function = MirFunction::new();
        function.name = Some("cast_pointer_to_integer".to_string());
        function.return_type = Some(void);
        let source_local =
            function.add_local(pointer, Mutability::Immutable, Some("p".to_string()));
        let result_local = function.add_local(number, Mutability::Immutable, Some("n".to_string()));
        let block = function.add_block();
        function
            .block_mut(block)
            .push_instruction(Instruction::Assign(
                Place::Local {
                    local: result_local,
                    projection: vec![],
                },
                Rvalue::Cast(
                    number,
                    Operand::Copy(
                        pointer,
                        Place::Local {
                            local: source_local,
                            projection: vec![],
                        },
                    ),
                    number,
                ),
            ));
        function.block_mut(block).terminator = Terminator::Return { value: None };

        let ir = MirToIr::new("cast", &arena)
            .generate_ir(&[function])
            .expect("valid pointer-to-integer cast should generate IR");
        assert!(ir.contains("ptrtoint i64* "), "{ir}");
    }

    #[test]
    fn projected_field_borrow_emits_typed_pointer_store_without_duplicate_ssa() {
        let mut arena = SemanticArena::new();
        let struct_ty = arena.intern_shahin_type(&ShahinType::Struct(
            "م".to_string(),
            vec![("حقل".to_string(), ShahinType::Str)],
        ));
        let ref_ty = arena.intern_shahin_type(&ShahinType::Ref(Box::new(ShahinType::Str), false));
        let void = arena.intern_shahin_type(&ShahinType::Void);

        let mut function = MirFunction::new();
        function.name = Some("projected_borrow".to_string());
        function.return_type = Some(void);
        let object = function.add_local(struct_ty, Mutability::Mutable, Some("ن".to_string()));
        let reference = function.add_local(ref_ty, Mutability::Immutable, Some("ر".to_string()));
        let block = function.add_block();
        function
            .block_mut(block)
            .push_instruction(Instruction::Assign(
                Place::local_only(reference),
                Rvalue::Borrow(
                    ref_ty,
                    BorrowKind::Shared,
                    Place::Local {
                        local: object,
                        projection: vec![Projection::Field(0)],
                    },
                ),
            ));
        function.block_mut(block).terminator = Terminator::Return { value: None };

        let ir = MirToIr::new("b3", &arena)
            .generate_ir(&[function])
            .expect("projected field borrow should generate valid IR");

        // The reference slot is `Ref(Str)` -> `alloca i8**`; the stored value
        // is the field address (`i8**`), so the store's pointer operand must
        // be `i8***`. The old lowering trimmed every trailing `*` and emitted
        // `store i8` into that slot.
        assert!(ir.contains("alloca i8**"), "{ir}");
        assert!(ir.contains("store i8** %"), "{ir}");
        assert!(!ir.contains("store i8 "), "truncated pointee store:\n{ir}");
        assert!(
            !ir.contains("ptrtoint i8** "),
            "pointer borrow must not round-trip through an integer:\n{ir}"
        );

        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for line in ir.lines() {
            let Some(rest) = line.trim().strip_prefix('%') else {
                continue;
            };
            let Some((name, _)) = rest.split_once(" = ") else {
                continue;
            };
            if name.chars().all(|c| c.is_ascii_digit()) {
                assert!(seen.insert(name), "duplicate SSA definition %{name}:\n{ir}");
            }
        }
    }

    #[test]
    fn floating_to_integer_cast_emits_typed_llvm_instruction() {
        let mut arena = SemanticArena::new();
        let number = arena.intern_shahin_type(&ShahinType::Number);
        let float = arena.intern_shahin_type(&ShahinType::Float64);
        let void = arena.intern_shahin_type(&ShahinType::Void);

        let mut function = MirFunction::new();
        function.name = Some("cast_float_to_integer".to_string());
        function.return_type = Some(void);
        let local = function.add_local(number, Mutability::Immutable, Some("n".to_string()));
        let block = function.add_block();
        function
            .block_mut(block)
            .push_instruction(Instruction::Assign(
                Place::Local {
                    local,
                    projection: vec![],
                },
                Rvalue::Cast(
                    number,
                    Operand::Constant(float, Constant::Float(2.5)),
                    number,
                ),
            ));
        function.block_mut(block).terminator = Terminator::Return { value: None };

        let ir = MirToIr::new("cast", &arena)
            .generate_ir(&[function])
            .expect("valid floating-to-integer cast should generate IR");
        assert!(ir.contains("fptosi double 2.5 to i64"), "{ir}");
    }

    #[test]
    fn test_collection_drops_use_type_specific_destructors() {
        let arena = SemanticArena::new();
        let mut converter = MirToIr::new("test", &arena);

        converter.emit_field_drops(
            "%array_slot",
            "i8*",
            &ShahinType::Array(Box::new(ShahinType::Str), None),
            0,
            &[0],
        );
        converter.emit_field_drops(
            "%list_slot",
            "i8*",
            &ShahinType::Generic("قائمة".to_string(), vec![ShahinType::Str]),
            1,
            &[0],
        );
        converter.emit_field_drops(
            "%map_slot",
            "i8*",
            &ShahinType::Generic("خريطة".to_string(), vec![ShahinType::Str, ShahinType::Str]),
            2,
            &[0],
        );
        converter.emit_field_drops(
            "%nested_array_slot",
            "i8*",
            &ShahinType::Array(
                Box::new(ShahinType::Array(Box::new(ShahinType::Str), None)),
                None,
            ),
            3,
            &[0],
        );
        converter.emit_field_drops(
            "%borrowed_string_slot",
            "i8*",
            &ShahinType::Ref(Box::new(ShahinType::Str), false),
            4,
            &[0],
        );

        let calls: Vec<&str> = converter
            .ir_lines
            .iter()
            .filter_map(|line| {
                if line.contains("call void @shahin_free(") {
                    Some("shahin_free")
                } else if line.contains("call void @shahin_array_free(") {
                    Some("shahin_array_free")
                } else if line.contains("call void @shahin_dict_free(") {
                    Some("shahin_dict_free")
                } else {
                    None
                }
            })
            .collect();

        assert_eq!(
            calls,
            [
                "shahin_free",
                "shahin_array_free",
                "shahin_free",
                "shahin_array_free",
                "shahin_dict_free",
                "shahin_free",
                "shahin_array_free",
                "shahin_array_free",
            ]
        );
        assert_eq!(
            converter
                .ir_lines
                .iter()
                .filter(|line| line.contains("call i64 @shahin_array_length("))
                .count(),
            4
        );
        assert_eq!(
            converter
                .ir_lines
                .iter()
                .filter(|line| line.contains("call i8* @shahin_array_element_ptr("))
                .count(),
            4
        );
        let registry = crate::runtime_abi::create_default_registry();
        assert!(registry.get("shahin_array_free").is_some());
        assert!(registry.get("shahin_dict_free").is_some());
    }

    #[test]
    fn test_array_drop_generates_nested_element_cleanup_loop() {
        let mut arena = SemanticArena::new();
        let array_type = arena.intern_shahin_type(&ShahinType::Array(
            Box::new(ShahinType::Array(Box::new(ShahinType::Str), None)),
            None,
        ));
        let void_type = arena.intern_shahin_type(&ShahinType::Void);
        let mut function = MirFunction::new();
        function.name = Some("drop_nested_array".to_string());
        function.return_type = Some(void_type);
        let local = function.add_local(array_type, Mutability::Mutable, Some("items".to_string()));
        let entry = function.add_block();
        function.blocks[entry].push_instruction(Instruction::Drop(
            Place::local_only(local),
            DROP_ID_UNASSIGNED,
        ));
        function.blocks[entry].set_terminator(Terminator::Return { value: None });

        let mut converter = MirToIr::new("test", &arena);
        let ir = converter
            .generate_ir(&[function])
            .expect("IR generation failed");

        assert!(
            ir.contains("array_drop_cond_"),
            "must iterate array elements"
        );
        assert!(
            ir.contains("@shahin_array_element_ptr"),
            "must locate each element"
        );
        assert!(
            ir.contains("call void @shahin_free("),
            "must drop nested strings"
        );
        assert!(
            ir.contains("call void @shahin_array_free("),
            "must free both array buffers"
        );
    }
}
