# Removal Dependency Graph — Shahin Compiler

> Phase F1.3: What breaks when each legacy component is removed.
> Last updated: 2026-07-18

---

## Notation

```
A ──→ B    = "A depends on B" (removing B breaks A)
[A]        = Removable at this dependency level
---        = Boundary between dependency tiers
```

---

## Tier 0 (Root Dependencies)

These are the deepest dependencies. Removing them affects everything above.

```
semantic.rs (LEG-003) ──────────────────────────────────────────────┐
    ├── ast_to_mir.rs (LEG-001)                                     │
    │   ├── main.rs (CLI default path)                              │
    │   ├── certification.rs (old_pipeline runner)                  │
    │   ├── regression_harness.rs (comparison tests)                │
    │   ├── golden tests (via old pipeline)                         │
    │   └── [LEG-002: legacy_type_adapter]                          │
    │                                                               │
    ├── [LEG-006: Variable struct] ──┐ (dead, no dependents)        │
    ├── [LEG-007: update_type] ──────┘                               │
    ├── [LEG-008: get_recursive] ────┘                               │
    ├── [LEG-009: is_var_in_current_scope] ──┐                      │
    ├── [LEG-010: is_var_in_outer_scope] ────┘                      │
    ├── [LEG-011: generic_functions] ──┐ (frozen, no dependents)     │
    ├── [LEG-012: imported_functions] ──┘                            │
    ├── [LEG-013: instantiated_generics] ──┐                        │
    ├── [LEG-094: errors() wrapper] ───────┤                        │
    │                                       │                        │
    └── semantic.rs.bak (LEG-092) ──┐ (file backup, no deps)         │
                                    │                                │
semantic_arena.rs ──────────────────────────────────────────────────┤
    ├── [LEG-004: type_param_stack] ──┐ (dead, no dependents)        │
    ├── [LEG-005: lookup_type_id] ────┘                              │
    └── arena_to_mir.rs ────────────────────────────────────────────┤
        ├── [LEG-015: define_var_with_type] ──┐ (dead, no deps)     │
        ├── [LEG-016: extract_enum_name] ──────┘                     │
        ├── [LEG-059..074: block unwraps (16)] ──┐ (ICE sites)      │
        │                                         │                  │
        └── certification.rs (arena_pipeline) ────┤                  │
            └── regression_harness.rs             │                  │
                                                   │                  │
mir_to_ir.rs ───────────────────────────────────────────────────────┤
    ├── [LEG-017: unary_op_to_string] ──┐                            │
    ├── [LEG-018: ir_type_for_place] ───┘                            │
    └── certification.rs (IR comparison)                             │
                                                                      │
parser.rs ──────────────────────────────────────────────────────────┤
    ├── [LEG-019: identifier()] ──┐                                  │
    ├── [LEG-020: is_field_name_token] ──┘                           │
    ├── [LEG-021: recover_to_statement_start] ──┐                    │
    ├── [LEG-022: recover_from_error] ──────────┘                    │
    └── [LEG-023: current_token_is]                                  │
                                                                      │
nll.rs ─────────────────────────────────────────────────────────────┤
    ├── [LEG-024: track_rvalue_last_uses]                            │
    └── [LEG-025: track_operand_last_uses]                           │
                                                                      │
region_inference.rs ────────────────────────────────────────────────┤
    ├── [LEG-026: graph field]                                       │
    ├── [LEG-027: num_region_vars field]                             │
    └── [LEG-028: num_region_vars param]                             │
                                                                      │
borrow_check.rs ────────────────────────────────────────────────────┤
    ├── [LEG-029: polonius_next field]                               │
    └── [LEG-030: analyze_variable_states_across_yields]             │
                                                                      │
parallel.rs ────────────────────────────────────────────────────────┤
    └── [LEG-031: Worker.id field]                                   │
```

---

## Tier 1 (Dead Code — Safe to Remove Immediately)

These have zero dependents. Removing them breaks nothing.

```
LEG-005  lookup_type_id           🟢 No callers
LEG-006  Variable struct          🟢 No readers
LEG-007  update_type              🟢 No callers
LEG-008  get_recursive            🟢 No callers
LEG-009  is_var_in_current_scope  🟢 No callers
LEG-010  is_var_in_outer_scope    🟢 No callers
LEG-014  current_stmt_idx         🟢 No callers
LEG-015  define_var_with_type     🟢 No callers
LEG-016  extract_enum_name        🟢 No callers
LEG-017  unary_op_to_string       🟢 No callers
LEG-018  ir_type_for_place        🟢 No callers
LEG-019  identifier()             🟢 No callers
LEG-020  is_field_name_token      🟢 No callers
LEG-021  recover_to_statement_start 🟢 No callers
LEG-022  recover_from_error       🟢 No callers
LEG-023  current_token_is         🟢 No callers
LEG-024  track_rvalue_last_uses   🟢 No callers
LEG-025  track_operand_last_uses  🟢 No callers
LEG-026  graph field              🟢 No readers
LEG-027  num_region_vars          🟢 No readers
LEG-028  num_region_vars param    🟢 No readers
LEG-029  polonius_next            🟢 No readers
LEG-030  analyze_variable_states  🟢 No callers
LEG-031  Worker.id                🟢 No readers
LEG-032..038  qamar/memory.rs     🟢 Dead cluster, no callers
LEG-039..042  qamar/safety.rs     🟢 Dead items, no callers
LEG-043..044  metrics/json.rs     🟢 No callers
LEG-045..046  lib.rs dead items   🟢 No callers
LEG-047..054  integration_tests   🟢 No test callers
LEG-092  semantic.rs.bak          🟢 Backup file, delete immediately
LEG-093  compile_ir_to_exe        🟢 Dead wrapper, never called
```

---

## Tier 2 (Temporary ICE Sites — Replace, Not Delete)

These are panic!/unwrap! sites that need structured error handling, not removal.

```
LEG-055  convert.rs unknown stmt  🟡 Replace panic! with Result
LEG-056  convert.rs unknown expr  🟡 Replace panic! with Result
LEG-057  normalizer.rs unknown stmt 🟡 Replace panic! with Result
LEG-058  normalizer.rs unknown expr 🟡 Replace panic! with Result
LEG-059..074  arena_to_mir unwraps  🟡 Replace unwrap with ICE reporting
LEG-075  mir_canonicalize merge   🟡 Replace unwrap with ICE reporting
LEG-076  mir_canonicalize pred    🟡 Replace unwrap with ICE reporting
LEG-077  lexer digit unwrap       🟡 Replace unwrap_or with default
LEG-078  diagnostic mutex lock    🟡 Handle PoisonError
LEG-079  ffi_safe CString         🟡 Return Result instead of panicking
```

---

## Tier 3 (Compatibility Wrappers — Remove After Old Pipeline)

These support the old pipeline. Remove only after old pipeline (LEG-001, LEG-003) is removed.

```
LEG-094  ast_to_mir::errors()     🟡 Depends on old pipeline
LEG-095  semantic::errors()       🟡 Depends on old pipeline
LEG-096  diagnostic push_message  🟡 Called from old pipeline code
```

---

## Tier 4 (Frozen Experimental — Remove After Generics)

These are placeholders for future features. Keep until Generics/Features phase.

```
LEG-004  type_param_stack         🔵 Needed for Generics
LEG-011  generic_functions        🔵 Needed for Generics
LEG-013  instantiated_generics    🔵 Needed for Generics
```

---

## Tier 5 (Infrastructure — Remove After E4)

These are the old parallel pipelines. Cannot remove until Arena becomes default and all callers are migrated.

```
LEG-001  ast_to_mir (old pipeline)     🔴 Depends on E4
LEG-003  semantic.rs (old analyzer)    🔴 Depends on E4
```

---

## Summary by Removal Tier

| Tier | Count | Type | Action |
|------|-------|------|--------|
| T0 (C0) | 1 | `.bak` file | Delete immediately |
| T1 (C1) | ~48 | Dead code | Remove in batch |
| T2 (C1) | ~21 | ICE sites | Replace with structured errors |
| T3 (C2) | 3 | Compatibility wrappers | Remove after old pipeline |
| T4 (C5) | 3 | Experimental fields | Remove after Generics |
| T5 (C5) | 2 | Whole pipelines | Remove after E4 (Arena default) |
