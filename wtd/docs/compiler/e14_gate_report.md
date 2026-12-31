# E1.4 Gate Report — Generic Surface Contract

**Date:** 2026-08-24
**Phase:** E1.4 (Generic Syntax + AST → full-surface contract)
**Verdict:** ✅ PASS

## Scope Decision (per user directive)

E1.4 was NOT "add `<ت>` to the parser" — the parser already supports generic
declarations (`parse_type_params_list`, parser.rs:395). Instead, E1.4 was
defined as a **Generic Surface Contract**: prove that real generic Shahin
code flows through the ENTIRE pipeline with correct semantics:

```
Source → Lexer → Parser → Arena AST → SemanticArena → TypeTerm / TypeVarKind
```

No authority switch occurred. The engine remains in shadow/pilot mode.

## The Contract (answers to the mandated questions)

| Question | Answer | Proof |
|---|---|---|
| What does `ت` mean? | A user-declared type parameter, distinct from inference vars | INV-E1-3; e14_three_var_kinds_are_distinct |
| Where does GenericParam live? | `TypeTerm::Var(TypeVarKind::GenericParam(id))` | e14_constraint_gen_allocates_generic_param_kind |
| How does it connect to TypeTerm? | ConstraintGen allocates via `fresh_generic_param()` sharing one id counter with inference vars | e14_generic_and_inference_vars_draw_distinct_ids |
| Can ت appear in return type? | YES — same GenericParam id as parameter position | e14_identity_function_same_param_in_param_and_return |
| Multiple parameters? | YES — distinct ids per param, return can reference any of them | e14_swap_function_records_two_params |
| Shadowing/scoping? | `GenericContext` scopes params to their declaration; no leakage | generics.rs G12/G13 gates + e14 tests |
| How does it reach MIR? | Via monomorphization templates (`GenericFnTemplate`), substitution by TypeVar-id map at instantiation time (existing mechanism, unchanged) | arena_to_mir.rs Phase 3/5 |
| When does it become concrete? | ONLY at instantiation (turbofish or call-site inference) — never before | e14_turbofish_substitution_via_context |
| Bounds? | Parsed (`ت: سمة`) and stored; bound checking deferred to E1.5 semantics | parse_type_params_list |

## Key Discovery — Engine Already Produces Correct Generic Facts

The pilot engine (shadow mode) produces **exactly correct canonical facts**
for generic declarations. This is stronger than expected:

```
دالة الهوية<ت>(س: ت) -> ت { ارجع س }
→ FunctionSignature {
    name: "الهويه",
    param_types: ["Var(GenericParam(0))"],
    return_type: "Var(GenericParam(0))",
  }

دالة تبادل<أ, ب>(س: أ، ص: ب) -> ب { ارجع ص }
→ FunctionSignature {
    name: "تبادل",
    param_types: ["Var(GenericParam(0))", "Var(GenericParam(1))"],
    return_type: "Var(GenericParam(1))",     // ب = second param ✓
  }

هيكل زوج<أ, ب> { أول: أ ثاني: ب }
→ StructFields {
    name: "زوج",
    fields: [("اول", "Var(GenericParam(0))"),
             ("ثاني", "Var(GenericParam(1))")],
  }
```

The identity contract holds: **param ت and return ت are the SAME
GenericParam id** — not two unrelated variables. This is real semantic
understanding of generics, flowing end-to-end.

## Known Normalization Behavior (documented, not a defect)

Names pass through ة→ه normalization ("الهوية"→"الهويه") and hamza
stripping ("أول"→"اول") before fact extraction. Tests assert on normalized
forms. If exact-source fidelity is ever needed for LSP hover, that is a
display-layer concern, not a semantic one.

## Test Results

### New gate suite: `tests/e14_generic_surface_contract.rs` — 27/27 ✅

Sections:
1. **Identity function core contract** (3): full pipeline runs; signature
   fact produced; param/return share one GenericParam id
2. **TypeVarKind separation** (3): GP≠IV≠LV; bridge preserves all three;
   BridgeType discriminates
3. **Multiple parameters** (2): swap function two distinct ids, return
   binding correct; GenericSignature distinct ids
4. **Generic struct** (3): pipeline runs; StructFields fact with distinct
   GenericParams; field references param in scope
5. **Instantiation contract** (5): substitution replaces only targeted
   params; unrelated params preserved; turbofish path via GenericContext;
   WrongArity rejection
6. **Full-shape round-trips** (3): Function<GP>->GP; nested mixed-kind
   (قائمة<Function<GP,IV>->LV>); NamedStruct with generic fields
7. **ConstraintGen allocation** (3): GenericParam kind allocated; InferenceVar
   kind allocated; ids drawn from shared counter but kinds kept distinct
8. **Pilot classification on generic code** (2)
9. **E1.1–E1.3 contracts still green** (3) + clean program (1)

### Full regression gate

| Suite | Result |
|---|---|
| lib tests (--test-threads=1) | 1664 passed, 0 failed (7 ignored) |
| architecture | 35 passed, 0 failed |
| test_arena_e2e | 45 passed, 0 failed |
| e11_type_identity_contract | 24 passed, 0 failed |
| e12_lossless_type_bridge | 31 passed, 0 failed |
| e13_type_engine_authority | 26 passed, 0 failed |
| **e14_generic_surface_contract** | **27 passed, 0 failed (NEW)** |
| certification_test | 10 passed, 0 failed |

**Zero regressions.**

## Success Criterion Check (per user mandate)

The criterion was NOT "parser test = PASS". It was:
> هل أستطيع كتابة Generic Shahin code حقيقي، ويفهمه الـcompiler بالطريقة الصحيحة؟

✅ `دالة الهوية<ت>(س: ت) -> ت { ارجع س }` produces a canonical fact where
the compiler demonstrably understands:
- ت is a declared type parameter (GenericParam kind, not inference)
- The same ت appears in parameter and return positions
- Two parameters get two distinct ids
- Struct fields reference their declaration-scoped parameters
- Instantiation replaces exactly the right ids and nothing else
- All three TypeVarKinds survive every representation boundary losslessly

## What Was NOT Done (deferred by design)

Per the incremental-promotion discipline:
- No authority switch — legacy engine remains authoritative
- No turbofish constraint generation in constraint_gen (call-site args are
  still ignored by the CG — E1.5 scope)
- No bounds enforcement during type checking (parsed + stored only — E1.5)
- No method-level generics (`StructMethod` has no type_params — backlog)
- No const-generic value propagation past parsing (backlog)
- Canonical TypeId-keyed generic registries remain unpopulated (E1.5/E1.6)

## Next Step

**E1.5 — Generic Function Semantics**: wire call-site instantiation
(turbofish + inferred) into constraint generation using the existing
`GenericContext.build_substitution_from_args` machinery proven here,
enforce parsed bounds via `check_generic_bounds`, and begin populating the
canonical generic registries.
