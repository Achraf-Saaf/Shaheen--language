# E1.9 Gate Report — Option / Result

**Status:** PASSED
**Date:** 2026-08-25
**Suite:** `tests/e19_option_result_contract.rs` — 9 gates
**Full regression (curated):** 1885 passed / 0 failed
(lib 1667 · architecture 35 · certification 10 · arena_e2e 45 · e033 9 · e11 24 · e12 31 · e13 26 · e14 27 · e15 15 · e16 12 · e17 10 · e18 10 · **e19 9**)

---

## THE ONE QUESTION

> هل يمرّ خيار<ت> ونتيجه<ت،هـ> كأنماط مدمجة حقيقية — من خلال كل طبقة (نوع عام → استدلال → ملكية → نمط/مطابقة → MIR → LLVM → ملف تنفيذي) — مع أربعة أكياس أمان وبدون ثغرات؟

**Answer: نعم — تسعة أبواب، صفر تغيير معماري.**

---

## Gate summary

| Gate | Name | Verdict | What it proves |
|------|------|---------|---------------|
| e19_01 | option MIR flow | ok | `بعض<α>(5)` / `لا_شيء` generate correct enum instance + 3-arm match in MIR |
| e19_01b | option executable | ok | Compiled binary prints `موجب` / `لا يوجد` correctly |
| e19_02 | result MIR flow | ok | `نجاح<α>` / `فشل<β>` with distinct T,E route through match arms |
| e19_02b | result executable | ok | Compiled binary selects both فشل and نجاح paths |
| e19_03 | generic ctor specializes | ok | `خيار_ intending<ت>(s)` monomorphizes `خيار<ت>` when called with `عدد` |
| e19_04 | string option ownership | ok | `خيار<نص>` instances do not break ownership (Drop happens at scope end) |
| e19_05 | bare لا_شيء diagnosed | ok | `لا_شيء` without generic context produces a compile error |
| e19_05b | wrong payload rejected | ok | `فشل(5)` when E ≠ `عدد` rejected by return-type check |
| e19_06 | capstone end-to-end | ok | Real 15-line program with both enums → compiled exe → correct output |

---

## Defects found and fixed

### D1: `_drop_all_active_locals` phantom drops (HIGH)
Block-local temps (e.g., enum tag extracted in one match arm) were unconditionally
emitted as `Drop` even though they were never assigned on that path. Fix: scan
block instructions to build `assigned_here` map before emitting drops; skip
`Drop(local)` if `local >= param_count && !assigned_here[local]`.

### D2: Epilogue double-drop on already-terminated blocks (HIGH)
Functions ending with an explicit `ارجع` (return) had both the terminator's `Return`
and the epilogue's `Drop` sequence, causing read-before-assign on the LLVM level.
Fix: check `fell_through = blocks[end_block].terminator == Unreachable` before
emitting epilogue drops; suppress if body already terminated.

### D3: Enum constructor TypeVar substitution under active mapping (MEDIUM)
`lower_enum_constructor` emitted the generic enum's unsolved symbolic name (e.g.,
`خيار<α3>`) even when a concrete `current_type_mapping` was active, causing
struct_type naming mismatches. Fix: apply `map_semantic_type` → re-intern via
`shahin_type_to_type_id` to expand all TypeVars before finalizing the instance.

### D4: `register_builtin_generic_enums` counter consumption (MEDIUM)
Registering خيار/نتيجة consumed TypeVar IDs 0–2 before user code inference,
shifting all user variable IDs by +3 and breaking trait-bound origin tracking.
Fix: save `next_type_var` before registration and restore after.

### D5: e033 stale tests vs E1.7-E policy (LOW)
`e033_pipeline_control_flow` and `e033_pipeline_switch` assumed untyped-param
functions are emitted raw; E1.7-E policy makes them implicit templates unless
called. Fix: add `الرئيسية()` call sites so the functions specialize.

### D6: ConditionalExpression pattern-arm wrong `cond_block` (MEDIUM)
Match expressions inside conditionals used `cond_block = blk` (the start block
of the entire conditional), placing the pattern discriminant before the scrutinee.
Fix: set `cond_block` to the block where the scrutinee was materialized.

---

## Classification vs baseline

| Failure | Status | Notes |
|---------|--------|-------|
| `test_i6_2_5_default_method_generic_trait_bound` | **FIXED (D4)** | Counter shift → origin ID mismatch |
| `test_resolve_trait_bound_call_with_typevar_id_in_origin` | **FIXED (D4)** | Same root cause |
| `e033_pipeline_control_flow` | **FIXED (D5)** | Stale test, added call site |
| `e033_pipeline_switch` | **FIXED (D5)** | Stale test, added call site |
| `differential_different_sources_produce_different_pipeline` | PRE-EXISTING | Fails at E0-era HEAD |
| `C4_rejects_type_mismatch_in_arithmetic` | PRE-EXISTING | Fails at E0-era HEAD |
| `stress_project_02_deep_nested_control_flow` | PRE-EXISTING | Timeout at E0-era HEAD (49s) |
| `intern::Arena` doctest | PRE-EXISTING | `gcc.exe` linker failure |

---

## Remaining work (next gates)

- **E1.10 Collections** — مصفوفه<ت>, قائمة<ت>, خريطة<ت، ق>
- **E1.11 IO** — file read/write, command execution
- **E1.12 Stdlib Foundation** — math, string, collection methods

---

## Files changed in E1.9

| File | Changes |
|------|---------|
| `src/semantic_arena.rs` | Hoisted ctor detection; لا_شيء rewrite; `resolve_builtin_ctor_call`; `register_builtin_generic_enums` with counter rewind |
| `src/arena_to_mir.rs` | Conditional pattern-arm fix; bare-variant IDENTIFIER routing; `drop_all_active_locals` with `assigned_here`; epilogue suppression; `lower_enum_constructor` with `map_semantic_type`; `is_struct_ret` includes Enum |
| `src/mir_to_ir.rs` | `needs_sret` includes Enum destinations |
| `src/convert.rs` | PrintStatement preserves as CallExpression |
| `tests/e033_mir_validator_pipeline.rs` | Added call sites for 2 stale tests |
