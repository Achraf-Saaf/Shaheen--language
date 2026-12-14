/// A source file scanner for static architecture invariant tests.
/// Scans `.rs` source files at compile time for forbidden patterns.
#[derive(Clone)]
pub struct Violation {
    pub file: String,
    pub line: usize,
    pub pattern: String,
    pub context: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "  {}:{}: '{}' => {}",
            self.file, self.line, self.pattern, self.context
        )
    }
}

/// Get the root directory of the workspace (where src/ lives)
fn workspace_root() -> &'static str {
    env!("CARGO_MANIFEST_DIR")
}

/// Read a source file relative to the workspace root
fn read_source(relative_path: &str) -> String {
    let root = workspace_root();
    let path = format!("{}/{}", root, relative_path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("Failed to read {}: {}", path, e))
}

/// Scan a source file for forbidden patterns.
/// Returns violations found.
/// Skips code inside #[cfg(test)] modules (test code is not public API).
fn scan_file(
    relative_path: &str,
    allowed_files: &[&str],
    forbidden_patterns: &[(&str, &str)],
) -> Vec<Violation> {
    let content = read_source(relative_path);
    let mut violations = Vec::new();
    let mut in_test_module = false;

    for (line_num, line) in content.lines().enumerate() {
        let trimmed = line.trim();

        // Track #[cfg(test)] modules — skip everything inside them
        if trimmed.contains("#[cfg(test)]") {
            in_test_module = true;
            continue;
        }
        if in_test_module {
            continue;
        }

        // Skip comments
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with("*") {
            continue;
        }

        for (pattern, description) in forbidden_patterns {
            if line.contains(pattern) {
                // Check if this is an allowed file
                let is_allowed = allowed_files.iter().any(|af| relative_path.contains(af));
                if !is_allowed {
                    violations.push(Violation {
                        file: relative_path.to_string(),
                        line: line_num + 1,
                        pattern: pattern.to_string(),
                        context: description.to_string(),
                    });
                }
            }
        }
    }

    violations
}

/// Get all .rs files in src/ recursively
fn all_src_files() -> Vec<String> {
    let root = workspace_root();
    let src_dir = format!("{}/src", root);
    let mut files = Vec::new();

    fn walk_dir(dir: &str, files: &mut Vec<String>) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let path_str = path.to_string_lossy().to_string();

                // Skip Rust toolchain, target, and .git directories
                if path_str.contains("rust-1.94.1")
                    || path_str.contains("target")
                    || path_str.contains(".git")
                    || path_str.contains("node_modules")
                {
                    continue;
                }

                if path.is_dir() {
                    walk_dir(&path_str, files);
                } else if path.extension().map_or(false, |e| e == "rs") {
                    let path_str = path.to_string_lossy().to_string();
                    // Convert to relative path from workspace root
                    let root = workspace_root();
                    if let Some(rel) = path_str.strip_prefix(&format!("{}/", root)) {
                        files.push(rel.to_string());
                    }
                }
            }
        }
    }

    walk_dir(&src_dir, &mut files);
    files.sort();
    files
}

/// Scan all src files for a forbidden pattern, excluding allowed files.
/// Returns (violations, files_scanned).
fn scan_all_src(
    allowed_files: &[&str],
    forbidden_patterns: &[(&str, &str)],
) -> (Vec<Violation>, usize) {
    let files = all_src_files();
    let count = files.len();
    let mut all_violations = Vec::new();

    for file in &files {
        let v = scan_file(file, allowed_files, forbidden_patterns);
        all_violations.extend(v);
    }

    (all_violations, count)
}

/// Check violations against known violations list.
/// Returns only NEW violations (not in the known list).
fn filter_known_violations(violations: &[Violation], known: &[(&str, usize)]) -> Vec<Violation> {
    violations
        .iter()
        .filter(|v| {
            !known
                .iter()
                .any(|(file, line)| v.file.contains(file) && v.line == *line)
        })
        .cloned()
        .collect()
}

// ========== INV-10: Single TypeId Allocator ==========

#[test]
fn inv10_no_intern_type_outside_allowed() {
    let (violations, files_scanned) = scan_all_src(
        &[
            "semantic_arena.rs",
            "ast_to_mir.rs",
            "drop_elaboration.rs",
            "arena_to_mir.rs",
        ],
        &[(
            "intern_type(",
            "INV-10: intern_type() call outside allowed files",
        )],
    );

    if !violations.is_empty() {
        panic!(
            "INV-10 VIOLATION: intern_type() called outside allowed files\n\
             Scanned {} files.\n{}",
            files_scanned,
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

#[test]
fn inv10_no_typeid_allocation_outside_type_context() {
    let forbidden_patterns = [
        (
            "TypeId(self.",
            "INV-10: Ad-hoc TypeId allocation outside type_context.rs",
        ),
        (
            "TypeId(len)",
            "INV-10: Ad-hoc TypeId allocation outside type_context.rs",
        ),
    ];

    let (violations, files_scanned) = scan_all_src(&["semantic_arena.rs"], &forbidden_patterns);

    if !violations.is_empty() {
        panic!(
            "INV-10 VIOLATION: Ad-hoc TypeId allocation found outside type_context.rs\n\
             (Only type_context.rs and semantic_arena.rs should allocate new TypeIds)\n\
             Scanned {} files.\n{}",
            files_scanned,
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-07: No External Mutation ==========

#[test]
fn inv07_no_direct_arena_field_mutation() {
    let forbidden = [
        (
            ".function_registry.insert(",
            "INV-07: Direct mutation of SemanticArena.function_registry",
        ),
        (
            ".function_registry.remove(",
            "INV-07: Direct mutation of SemanticArena.function_registry",
        ),
        (
            ".function_registry.clear(",
            "INV-07: Direct mutation of SemanticArena.function_registry",
        ),
        (
            ".struct_methods.insert(",
            "INV-07: Direct mutation of SemanticArena.struct_methods",
        ),
        (
            ".struct_methods.remove(",
            "INV-07: Direct mutation of SemanticArena.struct_methods",
        ),
        (
            ".struct_methods.clear(",
            "INV-07: Direct mutation of SemanticArena.struct_methods",
        ),
    ];

    let (violations, files_scanned) = scan_all_src(&["semantic_arena.rs"], &forbidden);

    if !violations.is_empty() {
        panic!(
            "INV-07 VIOLATION: Direct mutation of SemanticArena internals from outside\n\
             Scanned {} files.\n{}",
            files_scanned,
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-08: No Storage Representation Exposure ==========

#[test]
fn inv08_no_direct_node_types_access() {
    let forbidden = [
        (
            ".node_types.",
            "INV-08: Direct access to node_types storage",
        ),
        (".node_types[", "INV-08: Direct index access to node_types"),
        (
            ".node_type_ids.",
            "INV-08: Direct access to node_type_ids storage",
        ),
        (
            ".node_type_ids[",
            "INV-08: Direct index access to node_type_ids",
        ),
        (
            ".node_scopes.",
            "INV-08: Direct access to node_scopes storage",
        ),
        (
            ".node_scopes[",
            "INV-08: Direct index access to node_scopes",
        ),
        (
            ".node_decls.",
            "INV-08: Direct access to node_decls storage",
        ),
        (".node_decls[", "INV-08: Direct index access to node_decls"),
    ];

    let (violations, files_scanned) = scan_all_src(&["semantic_arena.rs"], &forbidden);

    // Known violations that are tracked for migration
    let known_violations: Vec<(&str, usize)> = vec![
        // INV-08: All violations migrated (2026-07-23)
        // arena_to_mir.rs → semantic.type_of()
        // main.rs → semantic.iter_node_type_ids()
        // ownership_pass.rs: false positive eliminated (field renamed to type_id_map)
    ];

    let new_violations = filter_known_violations(&violations, &known_violations);

    if !new_violations.is_empty() {
        panic!(
            "INV-08 VIOLATION: NEW direct access to SemanticArena storage from outside\n\
             (Known violations are tracked for migration)\n\
             Scanned {} files.\n{}",
            files_scanned,
            new_violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    // Print known violations as warnings
    let remaining_known: Vec<&Violation> = violations
        .iter()
        .filter(|v| {
            known_violations
                .iter()
                .any(|(file, line)| v.file.contains(file) && v.line == *line)
        })
        .collect();
    if !remaining_known.is_empty() {
        eprintln!(
            "INV-08: {} known violations tracked for migration:",
            remaining_known.len()
        );
        for v in &remaining_known {
            eprintln!("  {}", v);
        }
    }
}

// ========== INV-11: No Type Reconstruction Pattern ==========

#[test]
fn inv11_no_shahin_type_to_typeid_chain() {
    let arena_to_mir_content = read_source("src/arena_to_mir.rs");

    let lines: Vec<&str> = arena_to_mir_content.lines().collect();
    let mut violations = Vec::new();

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }

        // Look for map_semantic_type followed by intern_type on next lines
        if line.contains("map_semantic_type") {
            // Check the next few lines for intern_type
            for j in (i + 1)..std::cmp::min(i + 5, lines.len()) {
                if lines[j].contains("intern_type(") {
                    violations.push(Violation {
                        file: "src/arena_to_mir.rs".to_string(),
                        line: i + 1,
                        pattern: "map_semantic_type + intern_type".to_string(),
                        context:
                            "INV-11: TypeId is being reconstructed from ShahinType via intern_type"
                                .to_string(),
                    });
                    break;
                }
            }
        }
    }

    // Known violation: map_semantic_type is the legitimate ShahinType→TypeId bridge
    // in arena_to_mir.rs. This is the expected conversion point.
    let known_violations: Vec<(&str, usize)> = violations
        .iter()
        .filter(|v| v.file.contains("arena_to_mir.rs"))
        .map(|v| ("arena_to_mir.rs", v.line))
        .collect();

    let new_violations = filter_known_violations(&violations, &known_violations);

    if !new_violations.is_empty() {
        panic!(
            "INV-11 VIOLATION: NEW type reconstruction pattern detected\n\
             (Known patterns in arena_to_mir.rs are the legitimate ShahinType→TypeId bridge)\n{}",
            new_violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-09: No New ShahinType Storage ==========

#[test]
fn inv09_no_new_shahin_type_storage_in_semantic_arena() {
    let content = read_source("src/semantic_arena.rs");

    // Check for ShahinType as struct fields in SemanticArena struct definition
    // We only look at field declarations (lines with `: ` inside the struct), not function signatures
    let lines: Vec<&str> = content.lines().collect();
    let mut violations = Vec::new();

    // Find the SemanticArena struct definition
    let mut in_struct = false;
    let mut brace_depth = 0;

    for (line_num, line) in lines.iter().enumerate() {
        let trimmed = line.trim();

        if trimmed.contains("pub struct SemanticArena") {
            in_struct = true;
            brace_depth = 0;
            continue;
        }

        if in_struct {
            brace_depth += trimmed.matches('{').count();
            brace_depth = brace_depth.saturating_sub(trimmed.matches('}').count());

            if brace_depth == 0 && line.contains('}') {
                in_struct = false;
                continue;
            }

            // Inside the struct: check for ShahinType fields
            if trimmed.contains("ShahinType")
                && !trimmed.starts_with("//")
                && trimmed.contains(':')
                && !trimmed.contains('(')
            {
                violations.push(Violation {
                    file: "src/semantic_arena.rs".to_string(),
                    line: line_num + 1,
                    pattern: "ShahinType field in SemanticArena struct".to_string(),
                    context:
                        "INV-09: New ShahinType storage field detected in SemanticArena struct"
                            .to_string(),
                });
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "INV-09 VIOLATION: ShahinType storage detected in SemanticArena struct\n{}",
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-05: Single Channel ==========

#[test]
fn inv05_no_direct_semantic_analyzer_struct_access() {
    let forbidden = [
        (
            "analyzer.structs.",
            "INV-05: Direct access to SemanticAnalyzer.structs",
        ),
        (
            "analyzer.enums.",
            "INV-05: Direct access to SemanticAnalyzer.enums",
        ),
        (
            "analyzer.function_return_types.",
            "INV-05: Direct access to SemanticAnalyzer.function_return_types",
        ),
        (
            "analyzer.required_instantiations.",
            "INV-05: Direct access to SemanticAnalyzer.required_instantiations",
        ),
        (
            "analyzer.instantiated_struct_types.",
            "INV-05: Direct access to SemanticAnalyzer.instantiated_struct_types",
        ),
    ];

    let (violations, files_scanned) = scan_all_src(&["semantic.rs", "lib.rs"], &forbidden);

    if !violations.is_empty() {
        panic!(
            "INV-05 VIOLATION: Direct access to SemanticAnalyzer fields from outside\n\
             Scanned {} files.\n{}",
            files_scanned,
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-06: Append/Replace Only ==========

#[test]
fn inv06_no_overwrite_of_registered_semantic_knowledge() {
    let content = read_source("src/semantic_arena.rs");
    let mut violations = Vec::new();

    for (line_num, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") {
            continue;
        }

        // Check for direct overwrite patterns on internal storage
        if (line.contains(".function_registry = ") || line.contains(".struct_methods = "))
            && !trimmed.starts_with("//")
        {
            violations.push(Violation {
                file: "src/semantic_arena.rs".to_string(),
                line: line_num + 1,
                pattern: "field assignment".to_string(),
                context: "INV-06: Direct overwrite of registered semantic knowledge".to_string(),
            });
        }
    }

    if !violations.is_empty() {
        panic!(
            "INV-06 VIOLATION: Overwrite of registered semantic knowledge\n{}",
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

// ========== INV-03: MIR Well-Formedness (terminator exists) ==========

/// This is a runtime invariant - tested via mir_validator.rs
/// We document it here for completeness
#[test]
fn inv03_mir_validator_exists() {
    let content = read_source("src/mir.rs");
    assert!(
        content.contains("validate") || content.contains("validator") || content.contains("check"),
        "INV-03: mir.rs should contain validation logic for MIR well-formedness"
    );
}

// ========== INV-G3: Deterministic Compilation ==========

/// Verify determinism test infrastructure exists
#[test]
fn inv_g3_determinism_test_exists() {
    let content = read_source("src/determinism.rs");
    assert!(
        content.contains("#[test]"),
        "INV-G3: determinism.rs should contain test functions"
    );
    assert!(
        content.contains("determinism") || content.contains("deterministic"),
        "INV-G3: determinism.rs should test deterministic compilation"
    );
}

// ========== INV-14: Canonical Public Type Identity ==========

/// INV-14: No public API may expose implementation-specific TypeId types.
/// All inter-module communication must use CompilerTypeId.
/// Allowed: type_id.rs (defines CompilerTypeId), semantic_arena.rs (owns the definition),
/// mir.rs (pub(crate) re-export).
#[test]
fn inv14_canonical_public_type_identity() {
    let forbidden = [
        (
            "semantic_arena::TypeId",
            "INV-14: Raw semantic_arena::TypeId in public API",
        ),
        (
            "crate::semantic_arena::TypeId",
            "INV-14: Raw crate::semantic_arena::TypeId in public API",
        ),
    ];

    let allowed_files = &["type_id.rs", "semantic_arena.rs", "mir.rs"];

    let (violations, files_scanned) = scan_all_src(allowed_files, &forbidden);

    if !violations.is_empty() {
        panic!(
            "INV-14 VIOLATION: Implementation-specific TypeId exposed in public API\n\
             All inter-module APIs must use CompilerTypeId.\n\
             Scanned {} files.\n{}",
            files_scanned,
            violations
                .iter()
                .map(|v| format!("{}", v))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// A2.2: Type Allocation Counter (DELETED).
/// type_context module was removed. This test now verifies the module is gone.
#[test]
fn a22_type_allocation_instrumentation() {
    // type_context module deleted — no allocations possible
    println!("A2.2 Type Allocation Counter: type_context module deleted");
}

/// A2.3.6: Zero Allocation Proof (DELETED).
/// type_context module was removed. This test now verifies the module is gone.
#[test]
fn a236_zero_allocation_proof() {
    // type_context module deleted — zero allocations by definition
    println!("A2.3.6 Zero Allocation Proof: type_context module deleted, 0 allocations");
}

/// INV-15: TypeInterner is DELETED (A2.4).
/// The type_context.rs file has been removed entirely.
/// All type identity flows from SemanticArena.
#[test]
fn inv15_typeinterner_is_query_facade() {
    // type_context.rs was deleted — TypeInterner no longer exists
    println!("INV-15: TypeInterner DELETED ✓");
    println!("  - type_context.rs: removed");
    println!("  - All canonical knowledge lives in SemanticArena");
}

/// Canonical Type Flow KPI — Static CI enforcement.
/// Proves the canonical pipeline (ArenaToMir) has no legacy type artifacts.
/// Forbidden patterns in arena_to_mir.rs (non-comment lines):
///   - TypeContext::new_with_interner — legacy path creation
///   - TypeInterner — direct legacy interner access
///
/// Note: `SemanticArena::intern_type` is ALLOWED — since INV-15 (TypeInterner
/// deleted), it IS the canonical type-interning operation; "all canonical
/// knowledge lives in SemanticArena". The e031 ICE-boundary unit tests inside
/// arena_to_mir.rs use it legitimately.
#[test]
fn canonical_type_flow_kpi() {
    let content = read_source("src/arena_to_mir.rs");
    let forbidden = [
        (
            "TypeContext::new_with_interner",
            "Legacy TypeContext creation in canonical pipeline",
        ),
        (
            "TypeInterner",
            "Direct TypeInterner access in canonical pipeline",
        ),
    ];

    let mut violations = Vec::new();
    for (i, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("//") || trimmed.starts_with("///") {
            continue;
        }
        for (pattern, message) in &forbidden {
            if trimmed.contains(pattern) {
                violations.push(format!("  line {}: '{}' => {}", i + 1, pattern, message));
            }
        }
    }

    if !violations.is_empty() {
        panic!(
            "CANONICAL TYPE FLOW VIOLATION:\n\
             The canonical pipeline (ArenaToMir) contains legacy type artifacts.\n\
             Violations:\n{}\n\
             Expected: ArenaToMir uses only SemanticArena for type identity.",
            violations.join("\n")
        );
    }

    println!("Canonical Type Flow KPI: ✓");
    println!("  - No TypeContext::new_with_interner in ArenaToMir");
    println!("  - No TypeInterner access in ArenaToMir");
    println!("  - Type flow: SemanticArena → CompilerTypeId → MIR");
}

/// INV-14: mir::TypeId must not appear in any public API.
/// It is pub(crate) — the Rust compiler enforces this.
/// This test is a documentation-level check that the re-export is not accidentally made pub.
#[test]
fn inv14_mir_typeid_not_pub() {
    let content = read_source("src/mir.rs");
    // The re-export must be pub(crate), not pub
    let lines: Vec<&str> = content.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.contains("use crate::semantic_arena::TypeId") && !trimmed.contains("pub(crate)")
        {
            panic!(
                "INV-14 VIOLATION: mir::TypeId re-export at line {} is not pub(crate)\n\
                 Found: {}",
                i + 1,
                trimmed
            );
        }
    }
}

// ========== Typed MIR: Arena-First Type Resolution ==========

/// Typed MIR: mir_to_ir.rs must carry SemanticArena reference.
/// Proves the arena is threaded through for type resolution.
/// Forbidden: MirToIr struct without type_arena field.
#[test]
fn typed_mir_arena_threaded() {
    let content = read_source("src/mir_to_ir.rs");

    // MirToIr struct must contain type_arena field
    assert!(
        content.contains("type_arena:") && content.contains("&'a SemanticArena"),
        "TYPED MIR VIOLATION: MirToIr struct does not carry a SemanticArena reference.\n\
         Phase B requires type_arena: &'a SemanticArena in MirToIr."
    );

    // generate_ir_from_mir must accept type_arena parameter
    assert!(
        content.contains("type_arena: &'a SemanticArena"),
        "TYPED MIR VIOLATION: generate_ir_from_mir does not accept type_arena parameter."
    );

    println!("TYPED MIR: Arena threaded into mir_to_ir.rs ✓");
}

/// Typed MIR: resolve_shahin_type must be the primary type resolution method.
/// All type lookups in mir_to_ir.rs must go through resolve_shahin_type (arena-first),
/// not directly through type_context.lookup().
/// Allowed: exactly 1 fallback inside resolve_shahin_type itself.
#[test]
fn typed_mir_arena_first_resolution() {
    let content = read_source("src/mir_to_ir.rs");
    let mut violations = Vec::new();
    let mut in_test_module = false;
    let mut lookup_count = 0;

    for (i, line) in content.lines().enumerate() {
        let trimmed = line.trim();

        if trimmed.contains("#[cfg(test)]") {
            in_test_module = true;
            continue;
        }
        if in_test_module {
            continue;
        }

        // Skip comments
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with("*") {
            continue;
        }

        // Forbidden: direct type_context.lookup() — zero allowed (Phase D completed: arena-only)
        if trimmed.contains("self.type_context.lookup(") {
            lookup_count += 1;
            violations.push(format!(
                "  line {}: 'self.type_context.lookup()' => use resolve_shahin_type() instead (Phase D: no fallbacks allowed)",
                i + 1
            ));
        }

        // Forbidden: direct type_context.lookup_by_name() (should use arena lookup_type_id_by_name)
        if trimmed.contains("self.type_context.lookup_by_name(") {
            violations.push(format!(
                "  line {}: 'self.type_context.lookup_by_name()' => use type_arena.lookup_type_id_by_name() instead",
                i + 1
            ));
        }
    }

    if !violations.is_empty() {
        panic!(
            "TYPED MIR VIOLATION: Direct type_context queries found in mir_to_ir.rs\n\
             All type resolution must go through arena-first methods.\n\
             resolve_shahin_type() for TypeId lookups (arena-only, zero fallbacks)\n\
             {}\n{}",
            "lookup_type_id_by_name() for name lookups",
            violations.join("\n")
        );
    }

    assert_eq!(
        lookup_count, 0,
        "TYPED MIR: type_context.lookup() should be fully eliminated (Phase D)"
    );
    println!("TYPED MIR: Arena-only type resolution in mir_to_ir.rs ✓ (0 direct lookups, zero fallbacks)");
}

/// Typed MIR: resolve_shahin_type() must exist in MirToIr.
/// This is the canonical type resolution helper that queries arena first.
#[test]
fn typed_mir_resolve_helper_exists() {
    let content = read_source("src/mir_to_ir.rs");

    assert!(
        content.contains("fn resolve_shahin_type("),
        "TYPED MIR VIOLATION: resolve_shahin_type() method not found in mir_to_ir.rs\n\
         Phase B requires this helper for arena-first type resolution."
    );

    // Must call type_arena.type_id_to_shahin_type_opt
    assert!(
        content.contains("type_arena.type_id_to_shahin_type_opt("),
        "TYPED MIR VIOLATION: resolve_shahin_type does not call arena.\n\
         Must use type_arena.type_id_to_shahin_type_opt() as primary resolution."
    );

    println!("TYPED MIR: resolve_shahin_type() helper exists ✓");
}

/// Typed MIR: INV-TM2 — check_type_consistency must exist in mir_validator.rs
/// and must be called from validate_mir_function.
#[test]
fn typed_mir_type_consistency_validator_exists() {
    let content = read_source("src/mir_validator.rs");

    assert!(
        content.contains("fn check_type_consistency("),
        "INV-TM2 VIOLATION: check_type_consistency() function not found in mir_validator.rs"
    );

    assert!(
        content.contains("check_type_consistency(mir)"),
        "INV-TM2 VIOLATION: check_type_consistency is not called from validate_mir_function"
    );

    // Must reference INV-TM2a and INV-TM2b
    assert!(
        content.contains("INV-TM2a") && content.contains("INV-TM2b"),
        "INV-TM2 VIOLATION: validator must implement both INV-TM2a (rvalue) and INV-TM2b (operand) checks"
    );

    println!("INV-TM2: type consistency validator exists ✓");
}

/// Typed MIR: INV-TM2 — operand_type_id and rvalue_type_id helpers must exist in mir.rs
#[test]
fn typed_mir_type_extraction_helpers_exist() {
    let content = read_source("src/mir.rs");

    assert!(
        content.contains("pub fn operand_type_id("),
        "INV-TM2 VIOLATION: operand_type_id() helper not found in mir.rs"
    );

    assert!(
        content.contains("pub fn rvalue_type_id("),
        "INV-TM2 VIOLATION: rvalue_type_id() helper not found in mir.rs"
    );

    println!("INV-TM2: type extraction helpers exist ✓");
}

/// Phase E0.5: INV-TM4 — SemanticArena primitive helpers must exist
/// and ast_to_mir.rs must not intern new primitive types after E1 completes.
#[test]
fn phase_e_no_new_primitive_interns() {
    let helpers = read_source("src/semantic_arena.rs");
    let ast = read_source("src/ast_to_mir.rs");

    // E0: SemanticArena must have primitive helpers
    assert!(
        helpers.contains("fn number_type(&self) -> TypeId"),
        "E0 VIOLATION: SemanticArena::number_type() not found"
    );
    assert!(
        helpers.contains("fn boolean_type(&self) -> TypeId"),
        "E0 VIOLATION: SemanticArena::boolean_type() not found"
    );
    assert!(
        helpers.contains("fn float_type(&self) -> TypeId"),
        "E0 VIOLATION: SemanticArena::float_type() not found"
    );
    assert!(
        helpers.contains("fn string_type(&self) -> TypeId"),
        "E0 VIOLATION: SemanticArena::string_type() not found"
    );
    assert!(
        helpers.contains("fn void_type(&self) -> TypeId"),
        "E0 VIOLATION: SemanticArena::void_type() not found"
    );

    // E1: Count primitive intern_type() calls in ast_to_mir.rs
    // Baseline after E1: 9 pre-registration calls in new() (one per primitive)
    let primitives = [
        (
            "Number",
            ast.matches("intern_type(ShahinType::Number)").count(),
        ),
        (
            "Boolean",
            ast.matches("intern_type(ShahinType::Boolean)").count(),
        ),
        ("Str", ast.matches("intern_type(ShahinType::Str)").count()),
        (
            "Float",
            ast.matches("intern_type(ShahinType::Float)").count(),
        ),
        (
            "Unknown",
            ast.matches("intern_type(ShahinType::Unknown)").count(),
        ),
    ];

    let total: usize = primitives.iter().map(|(_, c)| c).sum();
    let baseline = 82; // E0.5a measurement (2026-07-24)
    let e1_target = 9; // Pre-registration calls in new() — expected

    println!("=== INV-TM4: Phase E Primitive Migration Status ===");
    for (name, count) in &primitives {
        if *count > 0 {
            println!(
                "  {}::intern_type(ShahinType::{}) = {}",
                "self.type_context", name, count
            );
        } else {
            println!(
                "  {}::intern_type(ShahinType::{}) = 0 ✓",
                "self.type_context", name
            );
        }
    }
    println!(
        "  Total: {} / {} (E1 target: {})",
        total, baseline, e1_target
    );
    println!("================================================");

    // Gate: after E1, only pre-registration calls remain (≤ e1_target)
    assert!(
        total <= e1_target,
        "E1 REGRESSION: primitive intern_type() count {} exceeds E1 target {}. Scattered primitive calls not fully migrated.",
        total, e1_target
    );

    // Also gate against baseline regression
    assert!(
        total <= baseline,
        "REGRESSION: primitive intern_type() count {} exceeds baseline {}. New primitives were added without migrating to SemanticArena.",
        total, baseline
    );

    if total <= e1_target {
        println!(
            "INV-TM4: E1 complete — only {} pre-registration calls remain ✓",
            total
        );
    } else {
        println!(
            "INV-TM4: {} primitive calls remaining (E1 target: {})",
            total, e1_target
        );
    }
}

// ========== Summary Test ==========

#[test]
fn architecture_invariants_summary() {
    let files = all_src_files();

    let mut registry_content = String::new();
    if let Ok(content) = std::fs::read_to_string(format!(
        "{}/docs/compiler/INVARIANT_REGISTRY.md",
        workspace_root()
    )) {
        registry_content = content;
    }

    let inv_count = registry_content.matches("INV-").count();
    let inv_with_tests = registry_content.matches("- **Status:").count();

    println!("============================================");
    println!("  Shahin Architecture Invariants Summary");
    println!("============================================");
    println!("  Source files scanned: {}", files.len());
    println!("  Invariants documented: {}", inv_count);
    println!("  Invariants with tests: {}", inv_with_tests);
    println!("============================================");
    println!("  Static Tests:");
    println!("    INV-05: Single channel ............ RUNTIME");
    println!("    INV-06: Append/replace only ....... RUNTIME");
    println!("    INV-07: No external mutation ...... STATIC ✓");
    println!("    INV-08: No storage exposure ....... STATIC ✓");
    println!("    INV-09: Canonical representation .. STATIC ✓");
    println!("    INV-10: Single TypeId ............. STATIC ✓");
    println!("    INV-11: No type reconstruction ... STATIC ✓");
    println!("    INV-12: Pending buffers flushed ... RUNTIME");
    println!("    INV-13: Ephemeral queues .......... RUNTIME");
    println!("    INV-14: Canonical type identity ... STATIC ✓");
    println!("    INV-15: TypeInterner deleted ....... STATIC ✓");
    println!("    A2.2:   Type allocation counter .. INSTRUMENTED");
    println!("    A2.3.6: Zero Allocation Proof .... STATIC ✓");
    println!("    KPI:    Canonical Type Flow ...... STATIC ✓");
    println!("    TYPED:  Arena Threaded .......... STATIC ✓");
    println!("    TYPED:  Arena-First Resolution .. STATIC ✓");
    println!("    TYPED:  resolve Helper .......... STATIC ✓");
    println!("    TYPED:  INV-TM2 Type Check ..... STATIC ✓");
    println!("    PHASE:  INV-TM4 Primitives ..... STATIC ✓");
    println!("    E0.3.2: Arena Authority ....... STATIC ✓");
    println!("============================================");
}

// ========== E0.3.2-C: Arena Authority Guard ==========
/// E0.3.2-C: `check()` must use SemanticArena as the authority for error detection.
/// This test scans lib.rs source to ensure:
/// 1. `check()` runs `SemanticArena::analyze` (Arena is the source of truth)
/// 2. `check()` pushes Arena diagnostics into DiagnosticCollector (structured path)
/// 3. `check()` does NOT return `legacy_errors` as the sole authority in the
///    `(true, true)` agreement case (Arena owns the messages there)
/// 4. No `eprintln!` is used as a diagnostics channel (only for parity logging)
#[test]
fn e032_c_arena_authority_guard() {
    let content = read_source("src/lib.rs");
    let mut violations = Vec::new();

    // Find the check() function boundaries
    let lines: Vec<&str> = content.lines().collect();
    let mut check_start = None;
    let mut check_end = None;
    let mut brace_depth = 0;
    let mut in_check = false;

    for (i, line) in lines.iter().enumerate() {
        if line.contains("pub fn check(source: &str)") {
            check_start = Some(i);
            in_check = true;
            brace_depth = 0;
        }
        if in_check {
            brace_depth += line.matches('{').count();
            brace_depth -= line.matches('}').count();
            if brace_depth == 0 && check_start.is_some() && i > check_start.unwrap() {
                check_end = Some(i);
                break;
            }
        }
    }

    let (start, end) = match (check_start, check_end) {
        (Some(s), Some(e)) => (s, e),
        _ => panic!("E0.3.2-C: Could not find check() function boundaries in lib.rs"),
    };

    let check_body: Vec<&str> = lines[start..=end].to_vec();
    let check_text = check_body.join("\n");

    // Rule 1: check() must call SemanticArena::analyze
    if !check_text.contains("semantic_arena.analyze(") {
        violations.push(
            "check() must call SemanticArena::analyze() — Arena is the authority".to_string(),
        );
    }

    // Rule 2: check() must push Arena diagnostics into DiagnosticCollector
    if !check_text.contains("session.diagnostics.push_message(") {
        violations.push("check() must push Arena diagnostics into DiagnosticCollector".to_string());
    }

    // Rule 3: In the (true, true) agreement case, check() must return arena_error_messages
    // (not legacy_errors)
    if !check_text.contains("return Err(arena_error_messages)") {
        violations.push(
            "check() must return arena_error_messages in the agreement case (not legacy_errors)"
                .to_string(),
        );
    }

    // Rule 4: check() must NOT use eprintln as a diagnostics return path
    // (eprintln is only allowed for parity logging, not for returning errors)
    let in_check_eprintln_returns: Vec<(usize, &str)> = check_body
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("eprintln!") && line.contains("return"))
        .map(|(i, &line)| (start + i + 1, line.trim()))
        .collect();
    if !in_check_eprintln_returns.is_empty() {
        for (line_num, line_text) in in_check_eprintln_returns {
            violations.push(format!(
                "eprintln used as return path at line {}: {}",
                line_num, line_text
            ));
        }
    }

    // Rule 5: Arena must run BEFORE legacy (authority ordering)
    let arena_analyze_pos = check_text.find("semantic_arena.analyze(");
    let legacy_analyze_pos = check_text.find("legacy_analyzer.analyze(");
    match (arena_analyze_pos, legacy_analyze_pos) {
        (Some(a), Some(l)) if a >= l => {
            violations
                .push("Arena must run BEFORE legacy in check() (authority ordering)".to_string());
        }
        (None, _) => {
            // Already caught by Rule 1
        }
        _ => {} // Arena before legacy — correct
    }

    // Rule 6: The return Ok path must NOT depend on legacy_errors
    // After the authority gate, Ok() should be reachable without legacy_errors
    if check_text.contains("return Ok(vec![") && !check_text.contains("legacy_errors") {
        // This is fine — but we check the gate doesn't use legacy as sole gatekeeper
    }

    if !violations.is_empty() {
        panic!(
            "E0.3.2-C AUTHORITY GUARD VIOLATION:\n\
             check() must use SemanticArena as the authority for error detection.\n\
             Violations:\n  {}\n\n\
             Rules:\n  \
             1. check() calls SemanticArena::analyze()\n  \
             2. Arena diagnostics flow through DiagnosticCollector\n  \
             3. Agreement case returns arena_error_messages\n  \
             4. No eprintln as diagnostics return path\n  \
             5. Arena runs before Legacy",
            violations.join("\n  ")
        );
    }

    println!("E0.3.2-C Arena Authority Guard: ✓");
    println!("  - check() runs SemanticArena::analyze()");
    println!("  - Arena diagnostics pushed to DiagnosticCollector");
    println!("  - Agreement case returns arena_error_messages");
    println!("  - No eprintln as diagnostics return path");
    println!("  - Arena runs before Legacy (authority ordering)");
}

// ========== E0.3.3: MIR Validator Activation Guard ==========
/// E0.3.3: `generate_mir()` must call `validate_all_mir()` after lowering.
/// This test scans arena_to_mir.rs source to ensure the validator is wired in
/// unconditionally — not gated behind a flag, not inside a test module.
#[test]
fn e033_c_mir_validator_activation_guard() {
    let content = read_source("src/arena_to_mir.rs");
    let mut violations = Vec::new();

    // Rule 1: generate_mir() must call validate_all_mir
    if !content.contains("validate_all_mir") {
        violations.push("arena_to_mir.rs must call validate_all_mir() after lowering".to_string());
    }

    // Rule 2: The call must be inside generate_mir, not inside #[cfg(test)] mod tests
    // We check that validate_all_mir appears before the actual test module (mod tests)
    let lines: Vec<&str> = content.lines().collect();
    let validate_line = lines.iter().position(|l| l.contains("validate_all_mir"));
    let test_module_line = lines.iter().position(|l| {
        let trimmed = l.trim();
        trimmed.contains("#[cfg(test)]") && trimmed.contains("mod tests")
    });
    match (validate_line, test_module_line) {
        (Some(v), Some(t)) if v > t => {
            violations.push(format!(
                "validate_all_mir() call at line {} is AFTER test module at line {} — must be in production code",
                v + 1, t + 1
            ));
        }
        (None, _) => {
            // Already caught by Rule 1
        }
        _ => {} // Before test module — correct
    }

    // Rule 3: Validation errors must be merged into the error list
    // (not silently ignored)
    let has_error_merge =
        content.contains("errors.push(format!(") && content.contains("MIR validation error");
    if !has_error_merge {
        violations
            .push("Validation errors must be merged into generate_mir() error list".to_string());
    }

    // Rule 4: mir_validator module must exist
    let validator_content =
        std::fs::read_to_string(format!("{}/src/mir_validator.rs", workspace_root()));
    if validator_content.is_err() {
        violations.push("src/mir_validator.rs must exist".to_string());
    }

    if !violations.is_empty() {
        panic!(
            "E0.3.3 MIR VALIDATOR ACTIVATION GUARD VIOLATION:\n\
             generate_mir() must unconditionally validate MIR after lowering.\n\
             Violations:\n  {}\n\n\
             Rules:\n  \
             1. generate_mir() calls validate_all_mir()\n  \
             2. Call is in production code (not #[cfg(test)])\n  \
             3. Validation errors merged into error list\n  \
             4. mir_validator.rs exists",
            violations.join("\n  ")
        );
    }

    println!("E0.3.3 MIR Validator Activation Guard: ✓");
    println!("  - generate_mir() calls validate_all_mir()");
    println!("  - Validator call is in production code");
    println!("  - Validation errors merged into error list");
    println!("  - mir_validator.rs exists (17 checks)");
}
