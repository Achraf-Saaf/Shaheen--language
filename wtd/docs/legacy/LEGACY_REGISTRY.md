# LEGACY REGISTRY — Shahin Compiler

> Phase F1: Official Legacy Inventory
> Last updated: 2026-07-18
> Total items: ~~91~~ 90 (Batch 1: 5 removed)

## Classification Key — F1 Revision

| Code | Type | Meaning | Disposition |
|------|------|---------|-------------|
| DEAD | Dead | Zero callers, zero dependents, safe to delete | Remove (Group A first) |
| ZMB | Zombie | Unused today but WILL be needed for Bootstrap/Self-host/Generics | Move to `experimental/` or `archive/` |
| RSV | Reserved | Intentionally kept placeholder (feature flags, Generics stubs) | Keep, tag "Reserved for Bootstrap" |
| LEG | Legacy | Old code with working replacement, still runs in default pipeline | Keep until replacement is default |
| EXP | Experimental | Prototype code never stabilized | Move to `experimental/` |
| ICE | ICE Site | panic!/unwrap! that needs structured error | Replace, don't delete |

## Priority Groups for T1 Removal

| Group | Content | Rule |
|-------|---------|------|
| A | Unused imports, private helpers, private dead functions | Safe — verify then remove |
| B | Dead structs, dead enums, dead impls | Needs review before removal |
| C | semantic, parser, mir, llvm dead items | Second review required before removal |
| D | unsafe, allocator, memory dead items | Do NOT delete now — Zero removal |

## Status Key

| Status | Meaning |
|--------|---------|
| Active | Still in use, no replacement timeline |
| Deprecated | Replacement exists, migration encouraged |
| Scheduled | Removal date assigned (T1 batch) |
| Frozen | Kept but no new development |
| Removed | Deleted from codebase |

---

## LEG-001: `ast_to_mir` — Old AST-to-MIR Pipeline

- **File:** `src/ast_to_mir.rs` (6428 lines)
- **Classification:** INF — Infrastructure
- **Status:** Deprecated
- **Replacement:** `arena_to_mir.rs`
- **Removal Target:** C5 (after Arena becomes default)
- **Dependencies:** `ast::Program`, `semantic::SemanticAnalyzer`, golden tests, regression harness, CLI default path, certification old-pipeline runner
- **Risk:** 🔴 — Entire code path, 21 ICE sites, `#[allow(deprecated)]` on entire impl block
- **Notes:** The default compiler pipeline (no `--arena`) uses this path. Removal requires making Arena the default first (E4).

---

## LEG-002: `resolve_type_from_identifier` — Deprecated Type Resolution

- **File:** `src/ast_to_mir.rs:1071`
- **Classification:** CMP — Compatibility
- **Status:** Deprecated (`#[deprecated(note = "Use SemanticArena::type_of(node_id) instead")]`)
- **Replacement:** `SemanticArena::type_of()`
- **Removal Target:** C4
- **Dependencies:** Called internally within `ast_to_mir.rs` only
- **Risk:** 🟢 — Single function, well-defined replacement

---

## LEG-003: `semantic.rs` — Old Semantic Analyzer

- **File:** `src/semantic.rs` (7077 lines)
- **Classification:** INF — Infrastructure
- **Status:** Deprecated
- **Replacement:** `semantic_arena.rs`
- **Removal Target:** C5
- **Dependencies:** `ast_to_mir`, serialization, CLI default path, certification old-pipeline runner
- **Risk:** 🔴 — Largest file in compiler, deeply coupled

---

## LEG-004: `semantic_arena` Struct Field — `type_param_stack`

- **File:** `src/semantic_arena.rs:144`
- **Classification:** EXP — Experimental
- **Status:** Frozen
- **Replacement:** N/A (planned for Generics)
- **Removal Target:** After Generics implementation
- **Dependencies:** None (never written to)
- **Risk:** 🟢 — Dead field, no functional impact

---

## LEG-005: `semantic_arena::lookup_type_id` — Unused Lookup

- **File:** `src/semantic_arena.rs:375`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Replacement:** Inline type resolution
- **Removal Target:** C1
- **Dependencies:** None (never called)
- **Risk:** 🟢

---

## LEG-006: `semantic.rs` — `Variable` Struct

- **File:** `src/semantic.rs:605`
- **Classification:** LEG — Legacy (struct IS used, 3 fields dead — `allocation_mode`, `lifetime`, `escape_status`)
- **Status:** Review needed — used by old semantic pipeline (LEG-003), not removable until E4
- **Replacement:** Remove dead fields from struct when refactoring old pipeline
- **Dependencies:** `Scope.variables`, old semantic analyzer
- **Risk:** 🟡 — Struct is alive, only fields are dead

---

## LEG-007: `semantic.rs::update_type` — Unused Method

- **File:** `src/semantic.rs:677`
- **Classification:** DEAD (Group A — private helper)
- **Status:** Removed (Batch 1, 2026-07-18)
- **Verification:** ripgrep zero external callers, only self-recursion inside fn body
- **Risk:** 🟢

---

## LEG-008: `semantic.rs::get_recursive` — Unused Method

- **File:** `src/semantic.rs:700`
- **Classification:** DEAD (Group A — private helper)
- **Status:** Removed (Batch 1, 2026-07-18)
- **Verification:** ripgrep zero external callers, only self-recursion
- **Risk:** 🟢

---

## LEG-009: `semantic.rs::is_var_in_current_scope` — Unused Method

- **File:** `src/semantic.rs:2203`
- **Classification:** DEAD (Group C — semantic, second review passed)
- **Verification:** ripgrep zero callers (private fn, never called)
- **Status:** Removed (Batch 4, 2026-07-18)
- **Risk:** 🟢

---

## LEG-010: `semantic.rs::is_var_in_outer_scope` — Unused Method

- **File:** `src/semantic.rs:2217`
- **Classification:** DEAD (Group C — semantic, second review passed)
- **Verification:** ripgrep zero callers (private fn, never called)
- **Status:** Removed (Batch 4, 2026-07-18)
- **Risk:** 🟢

---

## LEG-011: `semantic.rs` — `generic_functions` Field

- **File:** `src/semantic.rs:807`
- **Classification:** EXP — Experimental
- **Status:** Frozen
- **Replacement:** Planned for Generics phase
- **Removal Target:** After Generics
- **Dependencies:** None (never read)
- **Risk:** 🟢

---

## LEG-012: `semantic.rs` — `imported_functions` Field

- **File:** `src/semantic.rs:821`
- **Classification:** EXP — Experimental
- **Status:** Frozen
- **Replacement:** N/A
- **Removal Target:** C2
- **Dependencies:** None (never read)
- **Risk:** 🟢

---

## LEG-013: `semantic.rs` — `instantiated_generics` Field

- **File:** `src/semantic.rs:830`
- **Classification:** EXP — Experimental
- **Status:** Frozen
- **Replacement:** Planned for Generics phase
- **Removal Target:** After Generics
- **Dependencies:** None (never read)
- **Risk:** 🟢

---

## LEG-014: `ast_to_mir.rs::current_stmt_idx` — Unused Method

- **File:** `src/ast_to_mir.rs:280`
- **Classification:** DEAD (Group A — private helper)
- **Status:** Removed (Batch 1, 2026-07-18)
- **Verification:** ripgrep 1 match total (definition only)
- **Risk:** 🟢

---

## LEG-015: `arena_to_mir.rs::define_var_with_type` — Unused Method

- **File:** `src/arena_to_mir.rs:170`
- **Classification:** DEAD (Group A — private helper)
- **Status:** Removed (Batch 1, 2026-07-18)
- **Verification:** ripgrep 1 match total (definition only)
- **Risk:** 🟢

---

## LEG-016: `arena_to_mir.rs::extract_enum_name_from_type_id` — Legacy Method

- **File:** `src/arena_to_mir.rs:239`
- **Classification:** DEAD (Group A — private helper)
- **Status:** Removed (Batch 1, 2026-07-18)
- **Verification:** ripgrep 1 code match (definition only), 1 audit ref (string compare in dead_code_audit.rs)
- **Risk:** 🟢

---

## LEG-017: `mir_to_ir.rs::unary_op_to_string` — Unused Method

- **File:** `src/mir_to_ir.rs:2723`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Replacement:** N/A
- **Removal Target:** C1
- **Dependencies:** None
- **Risk:** 🟢

---

## LEG-018: `mir_to_ir.rs::ir_type_for_place` — Legacy Method

- **File:** `src/mir_to_ir.rs:2733`
- **Classification:** HIS — Historical
- **Status:** Scheduled (C1)
- **Replacement:** Local type inference in MIR passes
- **Removal Target:** C1
- **Dependencies:** None (never called)
- **Risk:** 🟢

---

## LEG-019–022: `parser.rs` Unused Methods

- **Files:**
  - LEG-019: `src/parser.rs:65` — `identifier()`
  - LEG-020: `src/parser.rs:77` — `is_field_name_token()`
  - LEG-021: `src/parser.rs:196` — `recover_to_statement_start()`
  - LEG-022: `src/parser.rs:204` — `recover_from_error()`
  - LEG-023: `src/parser.rs:1514` — `current_token_is()`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Replacement:** N/A
- **Removal Target:** C1
- **Dependencies:** None
- **Risk:** 🟢

---

## LEG-024: `nll.rs::track_rvalue_last_uses` — Unused

- **File:** `src/nll.rs:384`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Removal Target:** C1
- **Risk:** 🟢

---

## LEG-025: `nll.rs::track_operand_last_uses` — Unused

- **File:** `src/nll.rs:421`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Removal Target:** C1
- **Risk:** 🟢

---

## LEG-026–028: `region_inference.rs` Dead Fields

- **Files:**
  - LEG-026: `src/region_inference.rs:495` — `graph: ConstraintGraph`
  - LEG-027: `src/region_inference.rs:504` — `num_region_vars`
  - LEG-028: `src/region_inference.rs:513` — `num_region_vars` (constructor param)
- **Classification:** DEAD
- **Status:** Scheduled (C2)
- **Removal Target:** C2
- **Risk:** 🟢

---

## LEG-029–030: `borrow_check.rs` Dead Items

- LEG-029: `src/borrow_check.rs:155` — `polonius_next` field
- LEG-030: `src/borrow_check.rs:829` — `analyze_variable_states_across_yields()`
- **Classification:** EXP / DEAD
- **Status:** Scheduled (C2)
- **Removal Target:** C2
- **Risk:** 🟢

---

## LEG-031: `parallel.rs::Worker.id` — Unused Field

- **File:** `src/parallel.rs:133`
- **Classification:** DEAD (Group B — dead struct field)
- **Verification:** `Worker.id` never read, only written in constructor
- **Status:** Removed (Batch 3, 2026-07-18)
- **Risk:** 🟢

---

## LEG-032–038: `qamar/memory.rs` — Dead Allocation Subsystem

- **Files:**
  - LEG-032: `src/qamar/memory.rs:54` — `smart_allocate()`
  - LEG-033: `src/qamar/memory.rs:105` — `allocate_stack()`
  - LEG-034: `src/qamar/memory.rs:133` — `allocate_heap()`
  - LEG-035: `src/qamar/memory.rs:157` — `get_type_size()`
  - LEG-036: `src/qamar/memory.rs:175` — `reset_stack()`
  - LEG-037: `src/qamar/memory.rs:181` — `allocate_from_arena()`
  - LEG-038: `src/qamar/memory.rs:214` — `allocate_from_pool()`
- **Classification:** DEAD
- **Status:** Scheduled (C3)
- **Removal Target:** C3
- **Dependencies:** Internal only (form a dead cluster)
- **Risk:** 🟢 — Entire subsystem is unreferenced

---

## LEG-039–042: `qamar/safety.rs` Dead Items

- LEG-039: `src/qamar/safety.rs:14` — `UsageType::Local`
- LEG-040: `src/qamar/safety.rs:21` — `UsageType::Store`
- LEG-041: `src/qamar/safety.rs:29` — `UsageInfo.scope_level`
- LEG-042: `src/qamar/safety.rs:103` — `analyze_block()`
- **Classification:** DEAD
- **Status:** Scheduled (C2)
- **Removal Target:** C2
- **Risk:** 🟢

---

## LEG-043–044: `metrics/json.rs` Dead Functions

- LEG-043: `src/metrics/json.rs:3` — `json_escape()`
- LEG-044: `src/metrics/json.rs:24` — `kv_str()`
- **Classification:** DEAD (Group A — private dead functions)
- **Verification:** ripgrep zero external callers, dead cluster
- **Status:** Removed (Batch 2, 2026-07-18)
- **Risk:** 🟢

---

## LEG-045–046: `lib.rs` Test Helper Items

- LEG-045: `src/lib.rs:2344` — `LEXER_EXTERN_HEADER`
- LEG-046: `src/lib.rs:2359` — `strip_imports()`
- **Classification:** RESERVED (used by tests `test_compiler_lexer_sha`, `test_compiler_lexer_sha_mir`)
- **Status:** Frozen — active test dependency, do not remove
- **Risk:** 🟢

---

## LEG-047–054: `integration_tests.rs` Dead Test Helpers

- **Files:**
  - LEG-047: `src/integration_tests.rs:181` — `create_simple_function()`
  - LEG-048: `src/integration_tests.rs:215` — `create_function_with_constants()`
  - LEG-049: `src/integration_tests.rs:248` — `create_function_with_escapes()`
  - LEG-050: `src/integration_tests.rs:268` — `create_function_with_critical_edge()`
  - LEG-051: `src/integration_tests.rs:300` — `create_function_with_moves()`
  - LEG-052: `src/integration_tests.rs:325` — `create_function_with_phi()`
  - LEG-053: `src/integration_tests.rs:362` — `create_function_with_dead_code()`
  - LEG-054: `src/integration_tests.rs:386` — `create_function_with_expressions()`
- **Classification:** DEAD
- **Status:** Scheduled (C1)
- **Removal Target:** C1
- **Risk:** 🟢

---

## LEG-055: `convert.rs` — `panic!` on Unknown Statement

- **File:** `src/convert.rs:156`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Replacement:** Return `Result<..., ConversionError>`
- **Removal Target:** C1
- **Risk:** 🟡 — Risk of ICE when adding new AST nodes

---

## LEG-056: `convert.rs` — `panic!` on Unknown Expression

- **File:** `src/convert.rs:329`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Replacement:** Return `Result<..., ConversionError>`
- **Removal Target:** C1
- **Risk:** 🟡 — Risk of ICE when adding new AST nodes

---

## LEG-057: `normalizer.rs` — `panic!` on Unknown Statement

- **File:** `src/normalizer.rs:366`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Replacement:** Return `Result<..., NormalizationError>`
- **Removal Target:** C1
- **Risk:** 🟡

---

## LEG-058: `normalizer.rs` — `panic!` on Unknown Expression

- **File:** `src/normalizer.rs:653`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Replacement:** Return `Result<..., NormalizationError>`
- **Removal Target:** C1
- **Risk:** 🟡

---

## LEG-059–074: `arena_to_mir.rs` Block-ID Unwraps (16 ICE sites)

- **File:** `src/arena_to_mir.rs` — Multiple lines
  - LEG-059: line 876 — `LetStatement` block unwrap
  - LEG-060: line 882 — `LetStatement` block unwrap
  - LEG-061: line 910 — `ReturnStatement` block unwrap
  - LEG-062: line 915 — `ReturnStatement` block unwrap
  - LEG-063: line 934 — `IfStatement` cond block
  - LEG-064: line 958 — `ForStatement` inc block
  - LEG-065: line 965 — `ForStatement` body block
  - LEG-066: line 970 — `ForStatement` merge block
  - LEG-067: line 1046 — Expression block
  - LEG-068: line 1051 — Expression block
  - LEG-069: line 1155 — Loop block
  - LEG-070: line 1170 — Loop block
  - LEG-071: line 1181 — Loop block
  - LEG-072: line 1196 — Loop block
  - LEG-073: line 1526 — Function call block
  - LEG-074: line 1630 — Closure block
- **Classification:** TMP — Temporary (ICE sites)
- **Status:** Scheduled (C1)
- **Replacement:** Replace `unwrap()` with `if let Some(b) = ...` and structured ICE reporting
- **Removal Target:** C1
- **Risk:** 🟡 — Low probability but 16 identical patterns

---

## LEG-075: `mir_canonicalize.rs` — Block Merge Unwrap

- **File:** `src/mir_canonicalize.rs:125`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Removal Target:** C1
- **Risk:** 🟡

---

## LEG-076: `mir_canonicalize.rs` — Predecessor Unwrap

- **File:** `src/mir_canonicalize.rs:129`
- **Classification:** TMP — Temporary (ICE site)
- **Status:** Scheduled (C1)
- **Removal Target:** C1
- **Risk:** 🟡

---

## LEG-077: `lexer.rs` — Arabic Digit Unwrap

- **File:** `src/lexer.rs:563`
- **Classification:** TMP — Temporary (potential ICE)
- **Status:** Scheduled (C1)
- **Replacement:** `unwrap_or('0')` or structured error
- **Removal Target:** C1
- **Risk:** 🟢 — Very narrow edge case

---

## LEG-078: `diagnostic_collector.rs` — Mutex Lock Unwrap

- **File:** `src/diagnostic_collector.rs:34`
- **Classification:** TMP — Temporary
- **Status:** Scheduled (C2)
- **Replacement:** Handle `PoisonError` and recover
- **Removal Target:** C2
- **Risk:** 🟢 — Rare (requires thread panic while holding lock)

---

## LEG-079: `qamar/ffi_safe.rs` — `CString` Expect

- **File:** `src/qamar/ffi_safe.rs:68`
- **Classification:** TMP — Temporary
- **Status:** Scheduled (C2)
- **Replacement:** Return `Result` instead of panicking
- **Removal Target:** C2
- **Risk:** 🟢 — Only triggered by null byte in string

---

## LEG-080–091: `polonius.rs`, `analysis.rs`, `panic_audit.rs`, `unsafe_audit.rs`, etc.

- LEG-080: `src/polonius.rs:2205` — `num_regions` field (DEAD)
- LEG-081: `src/analysis.rs:139` — `MemorySSA.version` field (DEAD)
- LEG-082–091: (remaining `#[allow(dead_code)]` items in audit modules)

---

## LEG-092: `semantic.rs.bak` — Backup File in Source Tree

- **File:** `src/semantic.rs.bak`
- **Classification:** HIS — Historical
- **Status:** Scheduled (C0 — immediate)
- **Removal Target:** C0 (immediate deletion)
- **Risk:** 🟢 — Just a backup file

---

## LEG-093: `qamar/compile.rs::compile_ir_to_exe` — Dead Compatibility Wrapper

- **File:** `src/qamar/compile.rs:131`
- **Classification:** DEAD (Group A — unused public wrapper)
- **Verification:** ripgrep zero callers (pub use exists but no call sites)
- **Status:** Removed (Batch 2, 2026-07-18)
- **Risk:** 🟢

---

## LEG-094–097: `semantic.rs::errors()` and `ast_to_mir.rs::errors()` Legacy Wrappers

- LEG-094: `src/ast_to_mir.rs:198` — `errors()` legacy wrapper
- LEG-095: `src/semantic.rs:2074` — `errors()` legacy wrapper
- LEG-096: `src/diagnostic_collector.rs:151` — `push_message()` legacy entry
- **Classification:** CMP — Compatibility
- **Status:** Deprecated
- **Removal Target:** C5
- **Dependencies:** `regression_harness.rs` and certification comparison
- **Risk:** 🟡 — Removal requires updating comparison harness
