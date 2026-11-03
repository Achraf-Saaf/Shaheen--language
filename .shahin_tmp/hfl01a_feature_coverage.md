# SHAHIN feature coverage probe — hfl01a (read-only, working tree)
Date: 2026-11-03. Repo: A:\wtd\wtd. All tags OBSERVED (file:line from current tree).
Pipelines: **legacy** = normalize_program → semantic/mod.rs analyzer → ast_to_mir; **arena** = convert.rs → semantic_arena → arena_to_mir. CLI selects: `src/main.rs:598` `--arena` flag (default = legacy path; dual-pipeline comparison at main.rs:750-754).

---

## 1. Generics (نوع عام — via `<...>` angle-bracket params; NO keyword نوع_عام anywhere in src — OBSERVED: grep `نوع_عام` = 0 matches)

**Syntax — full, OBSERVED:**
- `src/parser.rs:411-470` `parse_type_params_list`: type params (`ت`), trait bounds `ت: سمة + سمة` (441-465, comma-in-bounds rejected with explicit Arabic grammar diagnostic at 455-457), const generics `ثابت N: عدد` (416-439).
- Called from fn (parser.rs:1057), struct (2870), impl (3419), impl-trait (3246). Turbofish `::<>` parser.rs:2171-2235. Angle-bracket type spelling with depth tracking parser.rs:2413-2435.
- AST: `src/ast.rs:646` "Type Parameter (Generics)".

**Semantics — OBSERVED:**
- type_inference/generics.rs, symbol_identity canonical ids (semantic_arena.rs:7461-7469 E1-INST-3). Bound satisfaction consults standard-trait authority: semantic_arena.rs:3172-3178 `generic_impl_could_satisfy` (blanket impls).
- No silent ignore found: bad arity rejected (tests/e14_generic_surface_contract.rs:214-221), inference barrier tests (mfc_a3).

**Lowering — OBSERVED: real monomorphization in BOTH pipelines:**
- legacy: ast_to_mir.rs:99-120 generic template tables; :989 "FOURTH PASS: Monomorphization"; specialized lowering :1184-1287; `current_generic_params` substitution :1989-1994, :3901-3919.
- arena: arena_to_mir.rs:254-264 `generic_fn_templates(_by_id)`, :1684-1751 template registration, :2180 "Phase 5: Monomorphization — work-queue", :93-97 + :2214-2224 I8.6 instantiation dependency graph + cycle detection; const generic substitution verified at arena_to_mir.rs:10527.

**Runtime — OBSERVED:** none needed; monomorphized duplicates compiled to plain MIR fns.
**Tests — OBSERVED:** e14_generic_surface_contract.rs (accepts + arity-reject), e15_generic_function_semantics.rs, e16_monomorphization_authority.rs, mfc_a1_generic_call_discovery.rs, mfc_a3_generic_inference_barrier.rs, arena_standard_trait_bound_cells.rs (full IR asserted).

**Verdict: مدعومة بالكامل** (compile-time monomorphization; no keyword — angle-bracket syntax only).

---

## 2. Traits (صفة / واجهة; impl = تطبيق; dyn)

**Syntax — OBSERVED:**
- Lexer keywords: `src/lexer.rs:385` `صفة`→Trait, `:386` `واجهة`→Trait, `:390` `تطبيق`→ImplTrait, `:371` `تنفيذ`→Impl. `:394` `dyn`→Token::Dyn (token.rs:84-85) — Latin `dyn`, no Arabic spelling.
- `parse_trait_statement` parser.rs:3967-4143 (methods, bounds, associated types; parser unit tests :4306-4396 assert TraitStatement shape). `parse_impl_trait_statement` :3241-3400: `تطبيق<ت> سمة لـ هدف { }`, generic impl target patterns (3300-3302), associated-type bindings (3335-3360), async methods inside impls accepted (3324-3327 — see async).
- `dyn Trait` accepted in var type annotations: parser.rs:704-718, 2120-2133 → type string "dyn X".
- AST: ast.rs:1658 TraitStatement, :1617 TraitAssociatedType, :1946 ImplTraitStatement, :2712 TraitBound.

**Semantics — OBSERVED, fail-closed with codes:**
- legacy: semantic/mod.rs:3711-3713 dispatch, `analyze_trait_statement` :3730, `analyze_impl_trait_statement` :3807.
- arena: semantic_arena.rs:7440-7445 post-analysis **coherence check** (`trait_checker::check_trait_coherence`) emitted as trait diagnostics; trait registry authority `type_inference/trait_registry.rs` (arena_to_mir.rs:313 `authoritative_registry`).
- Diagnostics catalog: `src/trait_diagnostics.rs:56-70` → TraitNotImplemented, MissingTraitBound, MissingTraitMethod, SuperTraitNotImplemented, DuplicateImpl, OverlappingImpl, AssocTypeMissing/Mismatch, MethodResolutionFailed, UnresolvedTraitCall, CoherenceViolation, AmbiguousMethodCall = **E20012** observed at trait_diagnostics.rs:481-494.
- Bound-violation rejection is explicit: tests/arena_standard_trait_bound_cells.rs second test asserts a struct without قابل_للطباعة is **rejected** (file mtime today 2026-11-03 19:53 — active work).

**Lowering — OBSERVED (static dispatch):**
- legacy: ast_to_mir.rs:933-946 ImplTrait methods lowered via `lower_trait_method`; trait methods share struct-method ABI signature table (:1945).
- arena: arena_to_mir.rs:306 `default_trait_mirs` (default-method MIR), :1852-1864 TraitDeclaration collection, :2214-2224 generic-impl gate for instantiation.

**dyn / trait objects — PARTIAL / orphaned, OBSERVED:**
- Type variants exist end-to-end: semantic/mod.rs:141, semantic_arena.rs:104, arena_to_mir.rs:683-686, ShahinType layout `{ i8*, i8* }` mir_to_ir.rs:1299-1303, drop/NLL treat as Move+needs-drop (drop_elaboration.rs:925, nll.rs:1880).
- BUT `src/vtable.rs` ("VTable Generation for Trait Objects (I10.3)") is referenced only by its own unit tests and `lib.rs:268` — **no consumer in semantic/lowering/codegen** (OBSERVED: grep VTableBuilder hits only vtable.rs + lib.rs). No dynamic-dispatch call emission found anywhere. No producer maps source `dyn X` string into TraitObject type in either type resolver (OBSERVED: all TraitObject occurrences are propagation/Display, not construction from source).

**Runtime — OBSERVED:** none; trait calls compile as direct mangled fn calls.
**Tests — OBSERVED:** c32_user_traits.rs, c34_super_traits_methods.rs (acceptance), arena_standard_trait_bound_cells.rs (acceptance + rejection), repo-root debug_trait.sha fixture; stdlib uses واجهة-ish spellings only as identifiers.

**Verdict: static traits = مدعومة بالكامل مع تشخيصات E20xxx (fail-closed); dyn/trait-objects = جزئية → صامتة at the edges** (syntax accepted, layout defined, but no vtable wiring — a `dyn` program cannot reach codegen through any producer path found; treat as reserved/unwired rather than dropped silently mid-pipeline).

---

## 3. FFI / extern (خارجي)

**Syntax — OBSERVED:** lexer.rs:346 `خارجي`→Token::Extern. parser.rs:605 → `parse_extern_statement` :966-1035: optional `دالة`, params with types (missing type defaults to عدد at :997-1002), `->`/`ك` return incl. `مؤشر<T>` full spelling (:1009-1019). AST ast.rs:733 ExternStatement. No fail-open fallthrough found.

**Semantics — OBSERVED, fail-closed:**
- legacy: semantic/mod.rs:5781 `analyze_extern_statement`, :2772 pre-register signature, :5912 emits **E30011 OWN_FFI_ABI_MISMATCH** (diagnostic.rs:498-504) when a declaration retypes a registered runtime symbol; `runtime_abi.rs:383/427` `verify_extern_signature(s)` — unregistered names pass by design (test runtime_abi.rs:1574).
- Calling an extern outside `غير_آمن`/unsafe is REJECTED: arena semantic_arena.rs:9715 "Calling an extern function requires an explicit unsafe block" (externs typed `ArenaTypeKind::UnsafeFunction` :8561-8568); legacy semantic/mod.rs:7051 same. Code E20004 (tests/extern_import_boundary.rs:5, 49-64, 147-169: reject-outside-unsafe / accept-inside-unsafe / imported-ordinary-stays-safe).

**Lowering — OBSERVED:**
- legacy: ast_to_mir.rs:953-966 registers extern return type under `get_c_runtime_name` (:10212-10269: sanitized-ASCII table حجز→shahin_malloc, طباعة→print_* etc.; unknown names → sanitized C identifier, i.e., real external symbol left to the linker). Call sites :8949 `known_extern_functions`.
- arena: declarations skipped as statements (arena_to_mir.rs:2103), calls renamed via `get_c_runtime_name` at :5675-5746.
- Backend: extern declarations emitted lazily (mir_to_ir.rs:744), Runtime ABI verification run at IR generation (mir_to_ir.rs:426-434; runtime_abi INV-RT-01..07, RUNTIME_ABI_VERSION certification_engine.rs:1184).

**Runtime — OBSERVED:** heavy real linking: `src/stdlib/ذاكرة.sha`, شبكة.sha, جيسون.sha, تشفير.sha, عمليات.sha … declare `خارجي` against the C runtime (shahin_* symbols, linked via repo link_wrapper/dummy_libs). SAFE_FFI_CONTRACT.md documents the boundary.

**Verdict: مدعومة بالكامل للـ FFI مع runtime-registry (صمامات fail-closed E20004 + E30011)**; arbitrary C linking = جزئية (works via name sanitization + linker, no `#[link]`/lib attribute).

---

## 4. async / await (تزامني / انتظر) — THE SILENT CLASS

**Syntax — OBSERVED, fully parses:** lexer.rs:382-383 `تزامني`/`تزامن`→Async, :384 `انتظر`→Await. parser.rs:594-601 `تزامني دالة`, :568-582 `عام تزامني دالة/صفة`, async closures/literals :2892-2936, async methods in impl/impl-trait/trait :3163/3324/4012/:4129; await expr parse :1314→`parse_await_expression` :1975 → AwaitExpression (ast.rs:1749). Parsing never fails.

**Semantics:**
- legacy: tracks `in_async` (semantic/mod.rs:989, 4646, 5716); await **outside** async → error "لا يمكن استخدام 'انتظر' إلا داخل دالة 'تزامني'" (:8691-8698, SemanticErrorType::InvalidOperation — plain string, no E-code). await **inside** async → silently accepted, returns awaited type unchanged; comment admits: "In a real implementation, we would check if awaited_type is a Future/Task … For now, we'll just return the type itself" (:8705-8708). There is no Future/Task type in the language.
- arena: **silent** — visitor signature ignores it (`_is_async: bool` semantic_arena.rs:7449-7458; also type_inference/constraint_gen.rs:1115, ownership_pass.rs:691); no Await node exists in ast_arena.rs; `convert.rs:1075-1076` **erases await**: `AwaitExpression` converts to just its inner expression. So arena accepts async fn as plain fn and await as identity, no diagnostic.

**Lowering:**
- legacy ast_to_mir: **zero Await handling** (OBSERVED: grep `Await` = 0). Unmatched expressions hit the placeholder tail `ast_to_mir.rs:4854-4858` — "For other expressions, return 0 as placeholder" → **`انتظر x` inside an async fn compiles to constant Int(0), discarding x (and its side effects)**. Silent miscompile.
- arena_to_mir: no async/await (nothing to lower — await already erased in convert). is_async never reaches MirFunction.

**Runtime — OBSERVED:** no executor, no task/future symbols; ABI/runtime registry has none. (خيوط.sha = OS threads via extern, unrelated.)

**Tests — OBSERVED:** only lexer-level (lexer.rs:221-236 token test; tests/audit_independent.rs:401 keyword-audit line). **No e2e/parsing/semantic test asserts accept-or-reject semantics of await/async.**

**Verdict: صامتة (dangerous)** — accepted syntactically in both pipelines; arena silently strips await; legacy silently lowers await→0. Only narrow fail-closed case: legacy await-outside-async string error (no code).

---

## 5. ABI attributes (as a user-facing language feature)

- **No attribute syntax exists**: no `#[...]`/attribute token, no `abi`/`اتفاقية` keyword (OBSERVED: token.rs has no Attr/ABI variant).
- "ABI" in this repo is an **internal contract**, not syntax: M1-ABI-AUTHORITY canonical-return-type discipline (ast_to_mir.rs:576/1632/2520/2618, arena_to_mir.rs:1653/2133/3475, mir.rs:836-838, mir_to_ir.rs:1899-1938 fail-closed panics "no canonical return type recorded", :8235), Runtime ABI registry (runtime_abi.rs, INV-RT-01..07, RUNTIME_ABI_VERSION), x86-64 MSVC struct-return convention (mir_to_ir.rs:267), certification gates (certification_engine.rs:1184-1191), metrics (metrics_dashboard.rs:103-106).
- **Verdict: لا يوجد أثر** as a language surface; as an internal invariant it is one of the most enforced concepts in the compiler.

---

## main.rs --stop-after interaction (OBSERVED)

- Debug hooks wired at main.rs:2634-2666; `requested_stop_stage`: mir | ir|llvm | exe/"" (no stop); **unknown value = WARN + ignore** (:2658-2664) — no fail-open on stage-name typos.
- `--stop-after mir` returns at :2375-2378 (after "shipping MIR, after the pass pipeline + gate" per :2640 comment) — all feature diagnostics (E20004, E30011, E20xxx trait, generics) already fired upstream, so they are unaffected. BUT it exits before `generate_ir_from_mir` (:2383) and before linking, so the backend fail-closed guards (Runtime-ABI verification mir_to_ir.rs:426-434, M1-ABI-AUTHORITY panics :1923) and **undefined extern C symbols** are not exercised — a program with a broken/missing FFI link "succeeds" through stop mir/ir by design. It also cannot catch the async await→0 miscompile (that happens earlier, silently, in lowering).

## LSP surface (src/lsp/symbols.rs — OBSERVED)

- Completions **advertise unsupported features**: "تزامني" → "دالة غير متزامنة" (:1686) and "انتظر" → "انتظار عملية غير متزامنة" (:1687) with no caveat — amplifies the silent async class in-editor. Trait/extern completions are accurate-ish: "صفه" (:1666), "خارجي" (:1675); symbol kinds Trait (:1482), extern fn shown "دالة خارجية" (:1255). Note completion "تنفيذ" (:1667) is Impl (lexer.rs:371), while trait-impl keyword is تطبيق — minor doc drift.

---

## Verdict table

| Feature | Syntax | Semantics | Lowering | Verdict |
|---|---|---|---|---|
| Generics `<ت>`/const/turbofish | full (parser.rs:411-470,2171) | bound checks + arity reject (E20xxx) | monomorphization both pipelines (ast_to_mir:989, arena_to_mir:2180) | مدعومة بالكامل |
| Traits صفة/واجهة/تطبيق (static) | full | fail-closed E20001-E20012 + coherence | lower_trait_method / default_trait_mirs | مدعومة بالكامل (static) |
| dyn trait objects | parsed (parser.rs:704-718) | type variant propagates | **no vtable wiring** (vtable.rs orphaned) | جزئية/غير موصولة |
| FFI خارجي | full | E20004 unsafe gate + E30011 ABI gate | registered + C-renamed + lazily declared | مدعومة بالكامل (runtime FFI); جزئية (arbitrary C) |
| async/await تزامني/انتظر | full parse | legacy: only await-outside-async string error; arena: **ignored** | legacy: **await→0 placeholder**; arena: await erased in convert | **صامتة (خطر)** |
| ABI attributes | لا يوجد | — | internal M1-ABI-AUTHORITY only | لا يوجد أثر |

## SILENT-acceptance cases (priority order)
1. **async/await** — legacy: `انتظر expr` inside `تزامني دالة` lowers to constant 0 (ast_to_mir.rs:4854-4858), dropping the awaited expression and its effects; arena: `convert.rs:1075-1076` deletes the await node, `_is_async` ignored (semantic_arena.rs:7458). No E-code anywhere; LSP actively completes both keywords (symbols.rs:1686-1687). No test asserts anything about await semantics.
2. **dyn Trait annotation** — parses and propagates as a type spelling, but nothing constructs a trait object or dispatches through vtable.rs (module used only by its own tests) → reserved feature masquerading as a usable type annotation.
3. **extern unknown-name linking** — declarations with names outside the runtime registry pass semantics by design (runtime_abi.rs:1574) and only fail at link time, which `--stop-after mir|ir` skips (main.rs:2375,2415).
