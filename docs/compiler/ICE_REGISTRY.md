# ICE Registry — Shahin Compiler Internal Compiler Errors

> Phase F1.6: Complete inventory of all panic!/unwrap! sites in production code
> Last updated: 2026-07-18
> Total ICE sites: 44

## Severity Key

| Severity | Meaning |
|----------|---------|
| 🟥 Critical | Panics on ANY valid input that reaches this code path |
| 🟧 High | Panics under unusual but reachable compiler states |
| 🟨 Medium | Possible in production, low probability |
| 🟩 Low | Theoretically possible but safe by construction |

## Status Key

| Status | Meaning |
|--------|---------|
| Active | Not yet addressed |
| Mitigated | Guard condition exists but still uses unwrap |
| Fixed | Replaced with proper error handling |

---

## Category A: `panic!()` / `unreachable!()` — Explicit ICE (10 sites)

| ICE | File | Line | Type | Message | Severity | Recovery | Status |
|-----|------|------|------|---------|----------|----------|--------|
| ICE-001 | `convert.rs` | 156 | `panic!` | "Unknown statement type in converter" | 🟥 Critical | No | Active |
| ICE-002 | `convert.rs` | 329 | `panic!` | "Unknown expression type in converter" | 🟥 Critical | No | Active |
| ICE-003 | `normalizer.rs` | 366 | `panic!` | "Unsupported statement type in normalizer!" | 🟥 Critical | No | Active |
| ICE-004 | `normalizer.rs` | 653 | `panic!` | "Unsupported expression type in normalizer!" | 🟥 Critical | No | Active |
| ICE-005 | `pass_manager/manager.rs` | 55 | `panic!` | "Pipeline '{}' not found" | 🟧 High | No | Active |
| ICE-006 | `pass_manager/manager.rs` | 100 | `panic!` | "Pass '{}' not found" | 🟧 High | No | Active |
| ICE-007 | `pass_manager/manager.rs` | 121 | `panic!` | "Pass '{}' not found" (duplicate) | 🟧 High | No | Active |
| ICE-008 | `polonius.rs` | 768 | `unreachable!` | BorrowKind match fallthrough | 🟧 High | No | Active |
| ICE-009 | `phase2.rs` | 20 | `panic!` | "Could not read file: {}" | 🟩 Low | No | Active |
| ICE-010 | `lexer.rs` | 563 | `unchar` | Arabic digit conversion overflow | 🟧 High | No | Active |

---

## Category B: `unwrap()` / `expect()` in Production (34 sites)

### B1: `arena_to_mir.rs` — Block ID unwraps (16 sites)

All follow pattern: `mir.blocks.get_mut(block).unwrap()` where `block` was created by `create_block()` immediately before.

| ICE | Line | Context | Severity | Status |
|-----|------|---------|----------|--------|
| ICE-011 | 876 | `LetStatement` lowering — block append | 🟧 High | Active |
| ICE-012 | 882 | `LetStatement` lowering — continue | 🟧 High | Active |
| ICE-013 | 910 | `ReturnStatement` lowering | 🟧 High | Active |
| ICE-014 | 915 | `ReturnStatement` lowering | 🟧 High | Active |
| ICE-015 | 934 | `IfStatement` conditional block | 🟧 High | Active |
| ICE-016 | 958 | `ForStatement` increment block | 🟧 High | Active |
| ICE-017 | 965 | `ForStatement` body block | 🟧 High | Active |
| ICE-018 | 970 | `ForStatement` merge block | 🟧 High | Active |
| ICE-019 | 1046 | Expression lowering | 🟧 High | Active |
| ICE-020 | 1051 | Expression lowering | 🟧 High | Active |
| ICE-021 | 1155 | Loop/repeat body block | 🟧 High | Active |
| ICE-022 | 1170 | Loop/repeat merge block | 🟧 High | Active |
| ICE-023 | 1181 | Loop/repeat cont block | 🟧 High | Active |
| ICE-024 | 1196 | Loop/repeat break block | 🟧 High | Active |
| ICE-025 | 1526 | Function call lowering (multiple blocks) | 🟧 High | Active |
| ICE-026 | 1630 | Closure lowering | 🟧 High | Active |

### B2: Pass Manager unwraps (4 sites)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-027 | `pass_manager/manager.rs` | 202 | CFG analysis unwrap | 🟨 Medium | Active |
| ICE-028 | `pass_manager/dataflow.rs` | 84 | `in_facts` block lookup | 🟨 Medium | Active |
| ICE-029 | `pass_manager/dataflow.rs` | 144 | `out_facts` block lookup | 🟨 Medium | Active |

### B3: `mir_canonicalize.rs` unwraps (2 sites)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-030 | `mir_canonicalize.rs` | 125 | Block not found during merge | 🟧 High | Active |
| ICE-031 | `mir_canonicalize.rs` | 129 | Predecessor not found during merge | 🟧 High | Active |

### B4: MIR CFG unwraps (1 site)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-032 | `mir_cfg.rs` | 158 | `new_idom.unwrap()` in intersect loop | 🟩 Low | Active |

### B5: `ast_to_mir.rs` guarded unwraps (8 sites)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-033 | `ast_to_mir.rs` | 2051 | StructLiteral downcast unwrap | 🟩 Low | Active |
| ICE-034 | `ast_to_mir.rs` | 2391 | Generics `<` position unwrap | 🟩 Low | Active |
| ICE-035 | `ast_to_mir.rs` | 2392 | Generics `>` position unwrap | 🟩 Low | Active |
| ICE-036 | `ast_to_mir.rs` | 4878 | `src_local_id` unwrap | 🟩 Low | Active |
| ICE-037 | `ast_to_mir.rs` | 5373 | Generics `<` position unwrap | 🟩 Low | Active |
| ICE-038 | `ast_to_mir.rs` | 5374 | Generics `>` position unwrap | 🟩 Low | Active |
| ICE-039 | `ast_to_mir.rs` | 5424 | Generics `<` position unwrap | 🟩 Low | Active |
| ICE-040 | `ast_to_mir.rs` | 5425 | Generics `>` position unwrap | 🟩 Low | Active |

### B6: Other unwraps (4 sites)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-041 | `incremental.rs` | 42 | `duration_since(UNIX_EPOCH)` | 🟩 Low | Active |
| ICE-042 | `incremental.rs` | 369 | `duration_since(UNIX_EPOCH)` | 🟩 Low | Active |
| ICE-043 | `main.rs` | 563,875,913 | Diagnostic renderer unwrap | 🟩 Low | Active |
| ICE-044 | `qamar/ffi_safe.rs` | 68 | CString null byte expect | 🟨 Medium | Active |

---

## Category C: Mutex Poisoning Risks (2 sites)

| ICE | File | Line | Context | Severity | Status |
|-----|------|------|---------|----------|--------|
| ICE-045 | `diagnostic_collector.rs` | 34-36 | Mutex lock unwrap (multiple) | 🟨 Medium | Active |
| ICE-046 | `diagnostic_collector.rs` | 125-137 | Mutex lock unwrap (multiple) | 🟨 Medium | Active |

---

## Priority Ranking for Fixes

### Tier 1 (Icebox Breakers — Fix First)
1. **ICE-001, ICE-002** — `convert.rs` panic! on unknown AST nodes
2. **ICE-003, ICE-004** — `normalizer.rs` panic! on unknown AST nodes

### Tier 2 (Common Failure Path)
3. **ICE-011 through ICE-026** — `arena_to_mir.rs` block-ID unwraps (16 sites batch-fix)
4. **ICE-030, ICE-031** — `mir_canonicalize.rs` block merge unwraps

### Tier 3 (Pass Manager Robustness)
5. **ICE-005, ICE-006, ICE-007** — Pass manager panic! on missing passes
6. **ICE-027, ICE-028, ICE-029** — Dataflow unwraps

### Tier 4 (Edge Cases)
7. **ICE-008** — `polonius.rs` unreachable! on new BorrowKind
8. **ICE-010** — `lexer.rs` Arabic digit overflow
9. **ICE-045, ICE-046** — Mutex poisoning
10. **ICE-044** — CString null byte
