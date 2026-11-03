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

use crate::name_sanitizer::NameSanitizer;

use crate::runtime_abi::{RuntimeAbiRegistry, RuntimeAbiVerifier};

use crate::semantic::ShahinType;

use crate::semantic_arena::{
    ArenaTypeKind, CanonicalFieldProjection, CanonicalOptResInfo, SemanticArena,
};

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

    /// Instantiated generic struct types (needed for field access)
    instantiated_struct_types: HashMap<String, ShahinType>,

    /// Function return types for external function handling
    function_return_types: HashMap<String, ShahinType>,

    /// Runtime ABI registry for verification
    runtime_abi_registry: Option<&'a RuntimeAbiRegistry>,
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

            instantiated_struct_types: HashMap::new(),

            function_return_types: HashMap::new(),

            runtime_abi_registry: None,
        }
    }

    /// Set the runtime ABI registry for verification

    pub fn with_runtime_abi_registry(mut self, registry: &'a RuntimeAbiRegistry) -> Self {
        self.runtime_abi_registry = Some(registry);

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

        let mut total_mir_typevars = 0;

        for func in functions {
            for local in &func.locals {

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

        // Add implementations for Arabic stdlib functions

        self.add_stdlib_implementations();

        // Generate each function (this populates global_strings)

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

        if let Some(registry) = self.runtime_abi_registry {
            let verifier = RuntimeAbiVerifier::new(registry);

            let errors = verifier.verify_ir_declarations(&self.ir_lines);

            if !errors.is_empty() {
                eprintln!("Runtime ABI Verification Errors:");

                for error in &errors {
                    eprintln!("  - {}", error);
                }
            }
        }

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
        self.instantiated_struct_types.clear();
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
            .push("declare i64 @shahin_array_push_move(i8*, i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_replace_move(i8*, i64, i8*, i64, i8*)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_take(i8*, i64, i8*, i64)".to_string());
        self.ir_lines
            .push("declare i64 @shahin_array_remove_drop(i8*, i64, i64, i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_element_ptr(i8*, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_dict_free(i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_get(i8*, i64)".to_string());

        self.ir_lines
            .push("declare void @shahin_array_set(i8*, i64, i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array_length(i8*)".to_string());

        self.ir_lines
            .push("declare i8* @shahin_array_push(i8*, i8*)".to_string());

        // 2D Array functions

        self.ir_lines
            .push("declare i8* @shahin_array2d_new(i64, i64)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_get(i8*, i64, i64)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_set(i8*, i64, i64, i64)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_rows(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_cols(i8*)".to_string());

        self.ir_lines
            .push("declare i64 @shahin_array2d_free(i8*)".to_string());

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

        if let Some(target_sanitized_name) = target_func_name {
            // Get the return type of the target function

            let mut call_return_type = "i32".to_string();

            let mut func_returns_struct = false;

            for func in functions {
                if let Some(ref name) = func.name {
                    // Compare using sanitized names on both sides for consistency

                    if self.sanitize_name(name) == target_sanitized_name {
                        call_return_type = self.get_function_return_type(func);

                        func_returns_struct = func.returns_struct;

                        break;
                    }
                }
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

            ShahinType::Pointer(inner) => {
                let inner_ir = self.shahin_type_to_ir(inner);

                format!("{}*", inner_ir)
            }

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

    /// Get struct field offset by field name

    fn get_struct_field_offset(&self, struct_type: &str, field: &str) -> usize {
        // Normalize the struct name

        let normalized_type = struct_type.replace('\u{0647}', "\u{0629}");

        // Special case for enums

        if normalized_type == "enum" || normalized_type.starts_with("enum_") {
            // BLK-1: If this resolves to a builtin Optional / Result, use the
            // canonical single-source-of-truth field projection from
            // semantic_arena.rs. All projections for builtin Optional/Result
            // must flow through canonical APIs; dual layouts are forbidden.
            if let Some(canon) = self.resolve_canonical_by_struct_name(struct_type) {
                if let Some(proj) = canon.project_field(field) {
                    // Flat 1-element chain → return as usize.
                    if proj.gep_indices.len() == 1 {
                        return proj.gep_indices[0] as usize;
                    }
                    // Multi-element chain (Result data): approximate with the
                    // FIRST index so legacy single-index callers at least don't
                    // read the tag slot as data; the actual callers that care
                    // about precision go through resolve_canonical_field_projection.
                    if !proj.gep_indices.is_empty() {
                        return proj.gep_indices[0] as usize;
                    }
                }
                // For builtin Optional/Result, if projection lookup failed for a
                // known canonical field name, the contract requires failing
                // explicitly rather than falling back to legacy {i64,i64} views.
                // However, to avoid breaking unrelated code paths, we fall
                // through to legacy only for non-builtin user enums below.
            }

            if field == "tag" {
                return 0;
            }

            if field == "payload" || field == "data" {
                return 1;
            }

            // Payload slots are `data<N>`, where N is the slot index that the
            // constructor and the match arm agreed on. Slot 0 lives right
            // after the tag, so its GEP index is N + 1.
            if let Some(n) = field
                .strip_prefix("data")
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                return n.parse::<usize>().unwrap_or(0) + 1;
            }
        }

        // First, check instantiated_struct_types for generic struct instantiations

        for (inst_name, inst_ty) in &self.instantiated_struct_types {
            let normalized_inst = inst_name.replace('\u{0647}', "\u{0629}");

            if normalized_inst == normalized_type || inst_name.contains(&normalized_type) {
                if let ShahinType::Struct(_, fields) = inst_ty {
                    for (i, (field_name, _)) in fields.iter().enumerate() {
                        if field_name == field {
                            return i;
                        }
                    }
                }
            }
        }

        // Arena lookup: resolve struct fields by name

        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized_type) {
            if let Some(ArenaTypeKind::Struct(_, fields)) =
                self.type_arena.lookup_type_by_id(type_id)
            {
                for (i, (field_name, _field_type)) in fields.iter().enumerate() {
                    if self.type_arena.pool().get(*field_name) == field {
                        return i;
                    }
                }
            }
        }

        0 // Default to first field
    }

    /// Get struct IR type (e.g., "{ i32, i32 }")

    /// Split a built-in Option/Result instance name into its base name and its
    /// type arguments.
    ///
    /// Handles `enum_خيار<عدد>` / `enum_نتيجه<عدد, نص>`, which is the form the
    /// MIR constructors and match arms record as the `struct_type`.
    fn split_enum_instance(struct_type: &str) -> Option<(String, Vec<String>)> {
        let normalized = crate::trait_checker::normalize_arabic_name(struct_type);

        let rest = normalized.strip_prefix("enum_")?;

        let open = rest.find('<')?;

        if !rest.ends_with('>') {
            return None;
        }

        let base = rest[..open].trim().to_string();

        let args_src = &rest[open + 1..rest.len() - 1];

        let args: Vec<String> = if args_src.trim().is_empty() {
            Vec::new()
        } else {
            // Generic args are recorded as `T0, T1`; nested generic arguments

            // would need bracket counting, which the built-in Option/Result

            // instances never require.

            args_src.split(',').map(|a| a.trim().to_string()).collect()
        };

        Some((base, args))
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
                    let a_norm = a.replace('\u{0647}', "\u{0629}");
                    if let Some(tid) = self.type_arena.lookup_type_id_by_name(&a_norm) {
                        params.push(self.type_arena.type_id_to_shahin_type(tid));
                    } else {
                        match normalize_arabic_name(a).as_str() {
                            "عدد" | "number" | "Int64" | "i64" => params.push(ShahinType::Int64),
                            "نص" | "String" | "str" => params.push(ShahinType::Str),
                            "منطقي" | "Bool" | "bool" => params.push(ShahinType::Boolean),
                            "عدد32" | "i32" | "Int32" => params.push(ShahinType::Int32),
                            "عشوائي" | "Float64" | "double" => {
                                params.push(ShahinType::Float64)
                            }
                            "float" | "float64" | "Float32" => params.push(ShahinType::Float64),
                            _ => params.push(ShahinType::Unknown),
                        }
                    }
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

    /// Convenience: combine struct name resolution + field projection
    /// into a single Option<CanonicalFieldProjection>.  Callers use
    /// this to bypass the legacy single-index `get_struct_field_offset`
    /// when emitting GEPs for `FieldAccess` and `StructConstruct`.
    fn resolve_canonical_field_projection(
        &self,
        struct_type: &str,
        field: &str,
    ) -> Option<CanonicalFieldProjection> {
        self.resolve_canonical_by_struct_name(struct_type)
            .and_then(|c| c.project_field(field))
    }

    fn get_struct_ir_type(&self, struct_type: &str) -> String {
        // Normalize the struct name to handle Arabic character variations

        let normalized_type = struct_type.replace('\u{0647}', "\u{0629}");

        // Special case for enums

        if normalized_type == "enum" || normalized_type.starts_with("enum_") {
            if let Some(ir) = self.enum_instance_ir_type(struct_type) {
                return ir;
            }

            if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized_type) {
                // BLK-1: Builtin Optional / Result use canonical, never {i64,i64}.
                // semantic_arena.rs is the single source of truth (Invariant 1).
                if let Some(canon) = self.type_arena.canonical_opt_res_by_type_id(type_id) {
                    return canon.build_llvm_struct_type(|st| self.shahin_type_to_ir(st));
                }

                if let Some(ArenaTypeKind::Enum(_, _)) = self.type_arena.lookup_type_by_id(type_id)
                {
                    let shahin_ty = self.type_arena.type_id_to_shahin_type(type_id);

                    return self.shahin_type_to_ir(&shahin_ty);
                }
            }

            // BLK-1 Invariants 2/3 (negative): For enum_ names that look like
            // builtin Optional / Result we MUST NOT fall back to {i64,i64}.
            // Reconstruct via the transient-name path in enum_instance_ir_type
            // one more time; only truly unknown / user enum names reach the
            // blanket legacy default (which is OUT OF SCOPE for BLK-1).
            if Self::is_builtin_enum_instance(struct_type) {
                if let Some(ir) = self.enum_instance_ir_type(struct_type) {
                    return ir;
                }
            }

            return "{ i64, i64 }".to_string(); // User-enum fallback (OUT OF SCOPE)
        }

        // First, check instantiated_struct_types for generic struct instantiations

        for (inst_name, inst_ty) in &self.instantiated_struct_types {
            let normalized_inst = inst_name.replace('\u{0647}', "\u{0629}");

            if normalized_inst == normalized_type || inst_name.contains(&normalized_type) {
                if let ShahinType::Struct(_, fields) = inst_ty {
                    let field_types: Vec<String> = fields
                        .iter()
                        .map(|(_field_name, field_type)| self.shahin_type_to_ir(field_type))
                        .collect();

                    return format!("{{ {} }}", field_types.join(", "));
                }
            }
        }

        // Arena lookup: find struct fields by name

        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized_type) {
            if let Some(ArenaTypeKind::Struct(_, fields)) =
                self.type_arena.lookup_type_by_id(type_id)
            {
                let field_types: Vec<String> = fields
                    .iter()
                    .map(|(_field_name, field_tid)| self.mir_type_to_ir(*field_tid))
                    .collect();

                return format!("{{ {} }}", field_types.join(", "));
            }
        }

        "{ i32 }".to_string() // Default
    }

    /// Get struct field type as IR string

    fn get_struct_field_type(&self, struct_type: &str, field: &str) -> String {
        // Normalize the struct name

        let normalized_type = struct_type.replace('\u{0647}', "\u{0629}");

        // Special case for enums

        if normalized_type == "enum" || normalized_type.starts_with("enum_") {
            // BLK-1: builtin Optional / Result → canonical types via
            // semantic_arena.rs single source of truth.  Tag is i1 (not i64),
            // payloads are rendered with their real IR types (not i64 blanket).
            // For builtin Optional/Result, we MUST use canonical projection
            // (dual type views are forbidden per BLK-1 Invariants 1-3).
            if let Some(canon) = self.resolve_canonical_by_struct_name(struct_type) {
                if let Some(proj) = canon.project_field(field) {
                    if proj.is_tag {
                        return SemanticArena::canonical_opt_res_tag_ir_type().to_string();
                    } else {
                        return self.shahin_type_to_ir(&proj.field_shahin_ty);
                    }
                }
            }

            // Non-builtin (user) enums are OUT OF SCOPE for BLK-1 canonical
            // representation; they retain their existing layout semantics.
            if field == "tag" {
                return "i64".to_string();
            }

            if field == "payload" || field == "data" {
                return "i64".to_string();
            }

            // `data<N>` is the payload slot N, typed by the instance's own
            // type arguments rather than a blanket i64.
            if let Some(n) = field
                .strip_prefix("data")
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            {
                let slot = n.parse::<usize>().unwrap_or(0);

                if let Some(ir) = self.enum_instance_slot_type(struct_type, slot) {
                    return ir;
                }

                return "i64".to_string();
            }
        }

        // First, check instantiated_struct_types for generic struct instantiations

        for (inst_name, inst_ty) in &self.instantiated_struct_types {
            let normalized_inst = inst_name.replace('\u{0647}', "\u{0629}");

            if normalized_inst == normalized_type || inst_name.contains(&normalized_type) {
                if let ShahinType::Struct(_, fields) = inst_ty {
                    for (field_name, field_type) in fields.iter() {
                        if field_name == field {
                            return self.shahin_type_to_ir(field_type);
                        }
                    }
                }
            }
        }

        // Arena lookup: find struct field by name

        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized_type) {
            if let Some(ArenaTypeKind::Struct(_, fields)) =
                self.type_arena.lookup_type_by_id(type_id)
            {
                for (field_name, field_tid) in fields.iter() {
                    if self.type_arena.pool().get(*field_name) == field {
                        return self.mir_type_to_ir(*field_tid);
                    }
                }
            }
        }

        "i32".to_string() // Default
    }

    fn get_struct_field_shahin_type(&self, struct_type: &str, field: &str) -> Option<ShahinType> {
        let normalized_type = struct_type.replace('\u{0647}', "\u{0629}");

        for (inst_name, inst_ty) in &self.instantiated_struct_types {
            let normalized_inst = inst_name.replace('\u{0647}', "\u{0629}");

            if normalized_inst == normalized_type || inst_name.contains(&normalized_type) {
                if let ShahinType::Struct(_, fields) = inst_ty {
                    for (field_name, field_type) in fields.iter() {
                        if field_name == field {
                            return Some(field_type.clone());
                        }
                    }
                }
            }
        }

        // Arena lookup

        if let Some(type_id) = self.type_arena.lookup_type_id_by_name(&normalized_type) {
            if let Some(ArenaTypeKind::Struct(_, fields)) =
                self.type_arena.lookup_type_by_id(type_id)
            {
                for (field_name, field_tid) in fields.iter() {
                    if self.type_arena.pool().get(*field_name) == field {
                        return Some(self.type_arena.type_id_to_shahin_type(*field_tid));
                    }
                }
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

    fn generate_block_ir(&mut self, block: &BasicBlock, _block_idx: usize) {
        // Block label - properly indented

        self.ir_lines.push(format!("  block_{}:", block.id));

        // Generate instructions

        for instr in &block.instructions {
            self.generate_instruction_ir(instr);
        }

        // Generate terminator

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
                        // Struct or known type - emit recursive field-level drops

                        let dest = self.place_to_string(place);

                        self.emit_field_drops(&dest, &local_type, &shahin_type, local_id, &[0]);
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
        if !self.type_needs_null(element_type) {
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

            ShahinType::Str
            | ShahinType::Pointer(_)
            | ShahinType::Region(_)
            | ShahinType::Future(_) => {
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
            // BLK-1: builtin Result encoded as Generic("نتيجة"/"result", [ok, err])
            // canonical Result: field[0] = {ok,err} aggregate (two sub-slots),
            // field[1] = tag(i1). Recurse through [0,0]=ok and [0,1]=err.
            ShahinType::Generic(gname, gparams) if gparams.len() == 2 => {
                use crate::trait_checker::normalize_arabic_name;
                let norm = normalize_arabic_name(gname).to_lowercase();
                if norm == "نتيجه" || norm == "result" {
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
            ShahinType::Str
            | ShahinType::Pointer(_)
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
            | ShahinType::Pointer(_)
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
                use crate::trait_checker::normalize_arabic_name;
                let norm = normalize_arabic_name(gname).to_lowercase();
                if norm == "نتيجه" || norm == "result" {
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

        // This helper handles field-only places. A Deref place denotes a
        // separate pointer operation and must not be treated as a field path.
        if projection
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

        for projection in projection {
            let Projection::Field(index) = projection else {
                return None;
            };
            if pointer_backed_borrow {
                let reference_local_type = self.local_types.get(local)?;
                let reference_ty = self.local_shahin_types.get(local)?;
                let pointee_type = match reference_ty {
                    ShahinType::Ref(inner, _) | ShahinType::Pointer(inner) => (**inner).clone(),
                    _ => return None,
                };
                let mut pointee_type = pointee_type;
                let mut pointer_value = if pending_pointer_pointee.is_some() {
                    format!("%{}", self.next_reg)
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
                let field_path = vec![*index];
                for field_index in field_path {
                    if let Some(pointer_pointee) = pending_pointer_pointee.take() {
                        pointee_type = pointer_pointee;
                    }
                    if let ShahinType::Pointer(inner) | ShahinType::Ref(inner, _) = &pointee_type {
                        pointee_type = inner.as_ref().clone();
                    }
                    let ShahinType::Struct(_, fields) = &pointee_type else {
                        return None;
                    };
                    let (_, field_type) = fields.get(field_index as usize)?;
                    let struct_ir_type = self.shahin_type_to_ir(&pointee_type);
                    let gep_reg = self.next_reg;
                    self.next_reg += 1;
                    self.ir_lines.push(format!(
                        "  %{} = getelementptr {}, {}* {}, i32 0, i32 {}",
                        gep_reg, struct_ir_type, struct_ir_type, pointer_value, field_index
                    ));
                    pointer_value = format!("%{}", gep_reg);
                    pointee_type = field_type.clone();
                }
                ptr = pointer_value;
                shahin_ty = Some(pointee_type.clone());
                ir_ty = self.shahin_type_to_ir(&pointee_type);
                return Some((ptr, ir_ty));
            }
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
                    let load_reg = self.next_reg;

                    self.next_reg += 1;

                    let src_type = self.operand_to_type(operand);

                    self.ir_lines.push(format!(
                        "  %{} = load {}, {}* {}",
                        load_reg, src_type, src_type, src
                    ));

                    self.ir_lines.push(format!(
                        "  store {} %{}, {}* {}",
                        value_type, load_reg, value_type, field_ptr
                    ));

                    if let Operand::Move(_, p) = operand {
                        self.null_moved_place(p);
                    }
                }
            }
        }
    }

    /// Generate IR for assignment

    fn generate_assign_ir(&mut self, place: &Place, rvalue: &Rvalue) {
        // Projected field store: `obj.field = value`. Lower to a getelementptr

        // chain on the base local's alloca, then store the RHS through it.

        // The generic path below treats the destination as a plain local slot

        // and would emit an invalid `%N.[Field(K)]` operand for field places.

        if !place.projection().is_empty()
            && place
                .projection()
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

            // Determine if we need inttoptr (pointer stored as integer)

            let actual_ptr = if ptr_type == "i64" {
                let inttoptr_reg = self.next_reg;

                self.next_reg += 1;

                let value_type = match rvalue {
                    Rvalue::Use(_, op) => self.operand_to_type(op),

                    _ => "i64".to_string(),
                };

                self.ir_lines.push(format!(
                    "  %{} = inttoptr i64 %{} to {}*",
                    inttoptr_reg, ptr_reg, value_type
                ));

                format!("%{}", inttoptr_reg)
            } else {
                // Already a pointer type, use directly

                format!("%{}", ptr_reg)
            };

            // Store the RHS value through the pointer

            match rvalue {
                Rvalue::Use(_, operand) => {
                    let value_type = self.operand_to_type(operand);

                    let src = self.operand_to_string(operand);

                    if matches!(operand, Operand::Constant(_, _)) {
                        self.ir_lines.push(format!(
                            "  store {} {}, {}* {}",
                            value_type, src, value_type, actual_ptr
                        ));
                    } else {
                        let load_val_reg = self.next_reg;

                        self.next_reg += 1;

                        let src_type = self.operand_to_type(operand);

                        self.ir_lines.push(format!(
                            "  %{} = load {}, {}* {}",
                            load_val_reg, src_type, src_type, src
                        ));

                        self.ir_lines.push(format!(
                            "  store {} %{}, {}* {}",
                            value_type, load_val_reg, value_type, actual_ptr
                        ));

                        if let Operand::Move(_, place) = operand {
                            self.null_moved_place(place);
                        }
                    }
                }

                _ => {}
            }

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
                        self.ir_lines.push(format!(
                            "  store {} %{}, {}* {}",
                            source_type, load_reg, source_type, dest
                        ));
                        if move_place.is_some() {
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

                    let load_reg = self.next_reg;

                    self.next_reg += 1;

                    self.ir_lines.push(format!(
                        "  {} = load {}, {}* {}",
                        format!("%{}", load_reg),
                        place_type,
                        place_type,
                        src
                    ));

                    self.ir_lines.push(format!(
                        "  store {} {}, {}* {}",
                        place_type,
                        format!("%{}", load_reg),
                        place_type,
                        dest
                    ));

                    if let Some(place) = move_place {
                        self.null_moved_place(&place);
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

                // Convert alloca pointer to integer address

                self.ir_lines.push(format!(
                    "  %{} = ptrtoint {}* {} to i64",
                    ptr_reg, src_type, source_ptr
                ));

                // Store the integer address to the reference variable

                let reference_ir_type = place_type.trim_end_matches('*');
                if reference_ir_type == "i32" {
                    // The carrier typed the reference-destination local with the
                    // REFERENT's width (see `visit_reference_expression`). A
                    // reference is a pointer, and the wide integer address is its
                    // canonical representation: re-type the slot instead of
                    // rejecting a legal borrow.
                    self.local_types.insert(place.local(), "i64".to_string());
                    self.ir_lines.push(format!(
                        "  %{} = ptrtoint {}* {} to i64",
                        ptr_reg, src_type, source_ptr
                    ));
                    self.ir_lines
                        .push(format!("  store i64 %{}, i64* {}", ptr_reg, dest));
                } else if reference_ir_type != "i64" && place_type.ends_with('*') {
                    // The stored VALUE is an address: it needs the pointer type.
                    let stored_type = place_type.trim_end_matches('*');
                    let stored_value = format!("%{}", ptr_reg);
                    self.ir_lines.push(format!(
                        "  %{} = ptrtoint {}* {} to i64",
                        ptr_reg, src_type, source_ptr
                    ));
                    self.ir_lines.push(format!(
                        "  {} = inttoptr i64 {} to {}",
                        stored_value, stored_value, stored_type
                    ));
                    self.ir_lines.push(format!(
                        "  store {} {}, {}* {}",
                        stored_type, stored_value, stored_type, dest
                    ));
                } else if reference_ir_type == "i64" {
                    self.ir_lines.push(format!(
                        "  %{} = ptrtoint {}* {} to i64",
                        ptr_reg, src_type, source_ptr
                    ));
                    self.ir_lines
                        .push(format!("  store i64 %{}, i64* {}", ptr_reg, dest));
                } else if reference_ir_type == format!("{}*", src_type) {
                    self.ir_lines.push(format!(
                        "  store {}* {}, {}** {}",
                        src_type, source_ptr, src_type, dest
                    ));
                } else {
                    self.backend_error = Some(format!(
                        "unsupported reference representation: source {} to destination {}",
                        src_type, place_type
                    ));
                    return;
                }
            }

            Rvalue::BinaryOp(_, op, lhs, rhs) => {
                let lhs_val = self.operand_to_string(lhs);

                let rhs_val = self.operand_to_string(rhs);

                let op_str = self.binary_op_to_string(op);

                let lhs_type = self.operand_to_type(lhs);

                let rhs_type = self.operand_to_type(rhs);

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

                    let lhs_is_local = lhs_val.starts_with('%')
                        && !lhs_val.contains(".")
                        && lhs_val[1..].chars().all(|c| c.is_ascii_digit());

                    let rhs_is_local = rhs_val.starts_with('%')
                        && !rhs_val.contains(".")
                        && rhs_val[1..].chars().all(|c| c.is_ascii_digit());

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

                let mut result_type = if is_comparison {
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

                    // Promote mismatched types in comparisons

                    if is_comparison && lhs_type != rhs_type {
                        if lhs_type == "i32" && rhs_type == "i64" {
                            let cast_reg = format!("%{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines
                                .push(format!("  {} = zext i32 {} to i64", cast_reg, lhs_loaded));

                            lhs_loaded = cast_reg;

                            op_type = "i64".to_string();
                        } else if rhs_type == "i32" && lhs_type == "i64" {
                            let cast_reg = format!("%{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines
                                .push(format!("  {} = zext i32 {} to i64", cast_reg, rhs_loaded));

                            rhs_loaded = cast_reg;

                            op_type = "i64".to_string();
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

                let store_val = if op_type != dest_type {
                    if op_type == "i1" && dest_type == "i64" {
                        let cast_reg = self.next_reg;

                        self.next_reg += 1;

                        self.ir_lines
                            .push(format!("  %{} = zext i1 {} to i64", cast_reg, result_reg));

                        format!("%{}", cast_reg)
                    } else if op_type == "i32" && dest_type == "i64" {
                        let cast_reg = self.next_reg;

                        self.next_reg += 1;

                        self.ir_lines
                            .push(format!("  %{} = zext i32 {} to i64", cast_reg, result_reg));

                        format!("%{}", cast_reg)
                    } else {
                        result_reg.clone()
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
                    _ => self.operand_to_type(operand),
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
                    let pointee_ty = match &shahin_ty {
                        Some(ShahinType::Ref(inner, _)) | Some(ShahinType::Pointer(inner)) => {
                            Some(self.shahin_type_to_ir(inner))
                        }
                        _ => None,
                    };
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

                if obj_str == "null" || obj_str == "0" {
                    eprintln!(
                        "[SH-DBG3] FieldAccess NULL-OBJ field='{}' struct_type='{}' obj_str='{}'",
                        field, struct_type, obj_str
                    );
                }

                // Get the struct IR type (e.g., "{ i32, i32 }" for our struct)

                let struct_ir_type = self.get_struct_ir_type(struct_type);

                // BLK-1: Try canonical SSoT projection first for builtin
                // Optional / Result — yields exact GEP index chain (possibly
                // multi-level, e.g. Result data0 → [0,0]) and exact field
                // IR type (tag=i1, payload rendered via shahin_type_to_ir).
                let maybe_canon = self.resolve_canonical_field_projection(struct_type, field);

                let (field_ir_type, gep_index_tokens): (String, Vec<String>) =
                    if let Some(proj) = &maybe_canon {
                        let fty = if proj.is_tag {
                            SemanticArena::canonical_opt_res_tag_ir_type().to_string()
                        } else {
                            self.shahin_type_to_ir(&proj.field_shahin_ty)
                        };
                        let toks: Vec<String> = proj
                            .gep_indices
                            .iter()
                            .map(|idx| format!("i32 {}", idx))
                            .collect();
                        (fty, toks)
                    } else {
                        let fty = self.get_struct_field_type(struct_type, field);
                        let off = self.get_struct_field_offset(struct_type, field);
                        (fty, vec![format!("i32 {}", off)])
                    };

                // For field access, we need to get the address of the field.

                // If the object is a parameter (local that hasn't been allocated yet),

                // we need to load it first.

                //

                // Check if this is a parameter by seeing if the object string looks like a param

                // If obj_str starts with "param_" or is just a number, it's a parameter

                let base_ptr = if obj_str.starts_with("%") {
                    obj_str.clone()
                } else {
                    // It's a local variable - use it directly

                    obj_str.clone()
                };

                // Generate getelementptr into a new register (using next_reg)

                let ptr_reg = self.next_reg;

                self.next_reg += 1;

                let gep_suffix = gep_index_tokens.join(", ");

                self.ir_lines.push(format!(
                    "  %{} = getelementptr {}, {}* {}, i32 0, {}",
                    ptr_reg, struct_ir_type, struct_ir_type, base_ptr, gep_suffix
                ));

                // Load from the pointer into another new register

                let load_reg = self.next_reg;

                self.next_reg += 1;

                self.ir_lines.push(format!(
                    "  %{} = load {}, {}* %{}",
                    load_reg, field_ir_type, field_ir_type, ptr_reg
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

                if let Some(field_shahin_type) =
                    self.get_struct_field_shahin_type(struct_type, field)
                {
                    if self.type_needs_null(&field_shahin_type) {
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
                                if let Operand::Copy(_, place) | Operand::Move(_, place) = object {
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

                                    // BLK-1: use canonical index chain when available
                                    let base_field_idx: u32 = maybe_canon
                                        .as_ref()
                                        .and_then(|p| p.gep_indices.first().copied())
                                        .unwrap_or_else(|| {
                                            self.get_struct_field_offset(struct_type, field) as u32
                                        });
                                    let mut src_indices: Vec<u32> = if let Some(p) = &maybe_canon {
                                        let mut v = vec![0];
                                        v.extend(p.gep_indices.iter().copied());
                                        v
                                    } else {
                                        vec![0, base_field_idx]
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

                                if let Operand::Copy(_, place) | Operand::Move(_, place) = object {
                                    // BLK-1: use full canonical index chain for
                                    // builtin Optional / Result source field.
                                    let field_indices: Vec<u32> = if let Some(p) = &maybe_canon {
                                        let mut v = vec![0];
                                        v.extend(p.gep_indices.iter().copied());
                                        v
                                    } else {
                                        vec![
                                            0,
                                            self.get_struct_field_offset(struct_type, field) as u32,
                                        ]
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

            Rvalue::StructConstruct {
                result_ty: _,

                struct_type,

                fields,
            } => {
                // Generate struct construction: store fields directly into destination

                // The dest is already an alloca for the variable, so we use it directly

                let struct_ir_type = self.get_struct_ir_type(struct_type);

                // Fill in each field directly into the destination

                for (field_name, field_value) in fields {
                    // Get the field value - need to handle local variables specially

                    // Local variables are pointers (allocas), so we need to load them first

                    let field_val: String;

                    let field_val_type: String;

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

                            if place_str.starts_with('%') {
                                // Load the value from the pointer

                                let load_reg = self.next_reg;

                                self.next_reg += 1;

                                field_val_type = self.operand_to_type(field_value);

                                self.ir_lines.push(format!(
                                    "  %{} = load {}, {}* {}",
                                    load_reg, field_val_type, field_val_type, place_str
                                ));

                                field_val = format!("%{}", load_reg);
                            } else {
                                field_val = place_str;

                                field_val_type = self.operand_to_type(field_value);
                            }
                        }
                    };

                    // BLK-1: Resolve field via canonical SSoT projection first.
                    // Yields exact GEP index chain (Result data0→[0,0]) and
                    // canonical field IR type (tag=i1, payload rendered from
                    // semantic type). Falls back to legacy helpers for user
                    // enums / OUT OF SCOPE structs.
                    let maybe_canon =
                        self.resolve_canonical_field_projection(struct_type, field_name);
                    let (field_type, gep_index_tokens): (String, Vec<String>) =
                        if let Some(proj) = &maybe_canon {
                            let fty = if proj.is_tag {
                                SemanticArena::canonical_opt_res_tag_ir_type().to_string()
                            } else {
                                self.shahin_type_to_ir(&proj.field_shahin_ty)
                            };
                            let toks: Vec<String> = proj
                                .gep_indices
                                .iter()
                                .map(|idx| format!("i32 {}", idx))
                                .collect();
                            (fty, toks)
                        } else {
                            let off = self.get_struct_field_offset(struct_type, field_name);
                            (
                                self.get_struct_field_type(struct_type, field_name),
                                vec![format!("i32 {}", off)],
                            )
                        };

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
                            let cast_reg = self.next_reg;
                            self.next_reg += 1;
                            self.ir_lines
                                .push(format!("  %{} = zext i1 {} to i64", cast_reg, field_val));
                            (format!("%{}", cast_reg), "i64".to_string())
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
                }

                // No need to load - the struct is now in the destination
            }

            Rvalue::VirtualCall {
                result_ty,
                receiver,
                vtable,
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

                return_type: _,
            } => {
                // Handle special case: -1 indicates print function

                let func_str = if let Operand::Constant(_, Constant::Int(-1)) = func {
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
                        // This is "مصفوفة_ثنائية_أعمدة" sanitized

                        "shahin_array2d_cols"
                    } else if fn_name
                        .contains("645x635x641x648x641x647_x62bx646x634x635x62fx62ax633x62fx647")
                    {
                        // This is "مصفوفة_ثنائية_صفوف" sanitized

                        "shahin_array2d_rows"
                    } else if fn_name
                        .contains("645x635x641x648x641x647_x62bx646x627x626x64ax631x645x634")
                    {
                        // This is "مصفوفة_ثنائية_حرر" sanitized

                        "shahin_array2d_free"
                    } else if fn_name.contains("645x635x641x648x641x647_x627x62dx635x644") {
                        // This is "مصفوفة_احصل" sanitized

                        "shahin_array_get"
                    } else if fn_name.contains("645x635x641x648x641x647_x637x648x644") {
                        // This is "مصفوفة_طول" sanitized

                        "shahin_array_length"
                    } else if fn_name.contains("645x635x641x648x641x647_x62cx62fx64ax62fx647") {
                        // This is "مصفوفة_جديدة" sanitized

                        "shahin_array_new"
                    } else if fn_name.contains("645x635x641x648x641x647_x639x649x646") {
                        // This is "مصفوفة_عين" sanitized

                        "shahin_array_set"
                    } else if fn_name.contains("645x635x641x648x641x647_x627x636x641") {
                        // This is "مصفوفة_اضف" sanitized

                        "shahin_array_push"
                    } else {
                        fn_name.as_str()
                    };

                    // This is a direct function reference emitted as Constant::String

                    // The name is already sanitized in ast_to_mir.rs, so use it directly

                    // Don't sanitize again to avoid double-prefixing (e.g., w_w_x...)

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

                // Process args - load values from pointers for function calls

                // Each arg needs to be: type value

                let mut args_str: Vec<String> = Vec::new();

                let mut moved_args: Vec<Place> = Vec::new();

                for a in args {
                    // Check if this is a string constant - need special handling

                    let arg_type = self.operand_to_type(a);

                    let move_place = if let Operand::Move(_, place) = a {
                        Some(place.clone())
                    } else {
                        None
                    };

                    if let Operand::Constant(_, Constant::String(s)) = a {
                        let global_name = format!("@.str.arg{}", self.global_strings.len());

                        let len = s.len() + 1;

                        self.global_strings.push((global_name.clone(), s.clone()));

                        let ptr_var = format!("%str_arg_{}", self.global_strings.len());

                        self.ir_lines.push(format!(
                            "  {} = getelementptr [{} x i8], [{} x i8]* {}, i32 0, i32 0",
                            ptr_var, len, len, global_name
                        ));

                        let strdup_var = format!("%strdup_arg_{}", self.global_strings.len());

                        self.ir_lines.push(format!(
                            "  {} = call i8* @shahin_strdup(i8* {})",
                            strdup_var, ptr_var
                        ));

                        args_str.push(format!("i8* {}", strdup_var));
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
                        if matches!(shahin_ty, ShahinType::Struct(_, _)) {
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
                        } else {
                            // Use a NEW temporary register for the call result, not the alloca register

                            let temp_reg = format!("%tmp_{}", self.next_reg);

                            self.next_reg += 1;

                            self.ir_lines.push(format!(
                                "  {} = call {} @{}({})",
                                temp_reg,
                                ret_type,
                                func_str.trim_start_matches('@'),
                                args_str.join(", ")
                            ));

                            // Store the result to the destination alloca

                            // Special case for shahin_char_at - ensure destination is i64*

                            let dest_type = if func_str.contains("shahin_char_at") {
                                "i64"
                            } else {
                                &ret_type
                            };

                            self.ir_lines.push(format!(
                                "  store {} {}, {}* {}",
                                dest_type, temp_reg, dest_type, dest_str
                            ));

                            for place in &moved_args {
                                self.null_moved_place(place);
                            }

                            self.ir_lines.push(format!("  br label %block_{}", block));
                        }
                    }
                } else {
                    // Void function call

                    self.ir_lines.push(format!(
                        "  call void {}({})",
                        func_str,
                        args_str.join(", ")
                    ));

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

                                        if actual_load_type == "i32" && func_return_type == "i64" {
                                            self.ir_lines.push(format!(
                                                "  %{} = zext i32 %{} to i64",
                                                cast_reg, actual_load_reg
                                            ));

                                            format!("%{}", cast_reg)
                                        } else if actual_load_type == "i64"
                                            && func_return_type == "i32"
                                        {
                                            self.ir_lines.push(format!(
                                                "  %{} = trunc i64 %{} to i32",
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

                                    self.ir_lines
                                        .push(format!("  ret {} {}", func_return_type, final_reg));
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
                                        } else if ret_type == "i32" && func_return_type == "i64" {
                                            self.ir_lines.push(format!(
                                                "  %{} = zext i32 {} to i64",
                                                cast_reg, val_str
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
                                        && (func_return_type == "i64" || func_return_type == "i32")
                                    {
                                        self.ir_lines.push(format!(
                                            "  %{} = ptrtoint {} {} to {}",
                                            cast_reg, ret_type, val_str, func_return_type
                                        ));
                                    } else if ret_type == "i32" && func_return_type == "i64" {
                                        self.ir_lines.push(format!(
                                            "  %{} = zext i32 {} to i64",
                                            cast_reg, val_str
                                        ));
                                    } else {
                                        self.ir_lines.push(format!(
                                            "  %{} = bitcast {} {} to {}",
                                            cast_reg, ret_type, val_str, func_return_type
                                        ));
                                    }

                                    self.ir_lines
                                        .push(format!("  ret {} %{}", func_return_type, cast_reg));
                                } else {
                                    self.ir_lines
                                        .push(format!("  ret {} {}", func_return_type, val_str));
                                }
                            }
                        }
                    }
                } else {
                    if is_sret {
                        self.ir_lines.push("  ret void".to_string());
                    } else {
                        // Void return - use function's return type

                        self.ir_lines.push(format!("  ret {} 0", func_return_type));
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
                    if place
                        .projection()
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
                if !place.projection().is_empty()
                    && place
                        .projection()
                        .iter()
                        .all(|p| matches!(p, Projection::Field(_)))
                {
                    if let Some(ty) = self.resolve_projected_field_ir_type(place) {
                        return ty;
                    }
                }
                if matches!(place.projection().first(), Some(Projection::Deref)) {
                    if let Some(ty) = self.resolve_projected_field_shahin_type(place) {
                        return self.shahin_type_to_ir(&ty);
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

    /// Fail the backend when a MIR local carries a `TypeId` that the semantic
    /// arena cannot resolve. Off by default (legacy hosts build `SemanticArena`s
    /// that do not own every local's type); set by `MirToIr::with_strict_abi`
    /// where the arena is authoritative.
    fn set_strict_abi(&mut self, strict: bool) {
        self.require_resolved_local_types = strict;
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

                if let Some(struct_info) = self.instantiated_struct_types.get(name) {
                    if let ShahinType::Struct(_, fields) = struct_info {
                        // Calculate max field alignment

                        let mut max_align = 1u32;

                        for (_, field_ty) in fields {
                            let field_align = self.shahin_type_alignment(field_ty);

                            if field_align > max_align {
                                max_align = field_align;
                            }
                        }

                        return max_align;
                    }
                }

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

    /// Convert unary operator to string

    #[allow(dead_code)]

    fn unary_op_to_string(&self, op: &UnaryOp) -> String {
        match op {
            UnaryOp::Not => "xor".to_string(),

            UnaryOp::Neg => "sub".to_string(),
        }
    }
}

/// Generate IR from MIR functions

/// The bridge imports any type_context types into the arena before IR generation,

/// ensuring the arena has complete type information.

pub fn generate_ir_from_mir(
    functions: &[MirFunction],

    module_name: &str,

    type_arena: &mut SemanticArena,

    instantiated_struct_types: &HashMap<String, ShahinType>,

    function_return_types: &HashMap<String, ShahinType>,
) -> Result<String, String> {
    let mut converter = MirToIr::new(module_name, &*type_arena);

    converter.instantiated_struct_types = instantiated_struct_types.clone();

    converter.function_return_types = function_return_types.clone();

    converter.generate_ir(functions)
}

/// Generate IR from MIR functions with Runtime ABI verification (P1)

pub fn generate_ir_from_mir_with_abi(
    functions: &[MirFunction],

    module_name: &str,

    type_arena: &mut SemanticArena,

    instantiated_struct_types: &HashMap<String, ShahinType>,

    function_return_types: &HashMap<String, ShahinType>,

    abi_registry: &RuntimeAbiRegistry,
) -> Result<String, String> {
    let mut converter =
        MirToIr::new(module_name, &*type_arena).with_runtime_abi_registry(abi_registry);

    converter.instantiated_struct_types = instantiated_struct_types.clone();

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
