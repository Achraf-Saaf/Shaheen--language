# MFC Investigation Report — Monomorphization Feature Completion

- Phase: **MFC (temporary, open)** — Investigation-only deliverable. **No commits, no `src/` edits, no new API.**
- Baseline: `3b2e018` (E16 CLOSED). Depends on: `track-b-findings.md` (F1–F8), `e-series-post-e16-review.md`.
- Scope: A (root architecture) · B (A1–A5 break-point map) · C (unified contract) · D (real library changes) · E (test-only pieces) · F (adversarial matrix) · G (A1–A5 dependency graph) · H (reclassification matrix).

---

## A. Root architecture of the current monomorphization pipeline

The pipeline is a **two-world design** that never shares identity:

**World 1 — Semantic name-strings (`semantic_arena.rs`).** A single analysis pass walks every call expression and decides *on the spot* whether a generic instantiation is needed. If yes it emits an instantiation request whose payload is `(param_name, concrete_type_name)` **string pairs**:

- `build_param_name_map` (L2757): for each declared value-param whose type is a `TypeVar`, emits `(info.name, arena_type_kind_name(arg_type))`.
- `arena_type_kind_name` (L2944): stringifies a type; **`TypeVar` falls into `_ => "غير_معروف"`** (L2963). This is the first chain break.
- Emitters: `push_generic_instantiation` (L2719, bound-check + push), standalone call (L4673–4688), method-call Path A/B (L4900–4917 / L4919–4951), generic type-use (L5105–5124).
- Requests accumulate on `SemanticArena.instantiation_requests` (L311).

**World 2 — ArenaToMir lowering (`arena_to_mir.rs`), `generate_mir` 5 phases:**

1. **Phase 1/2** (L716–828): register structs/methods; lower **non-generic** functions to MIR; store generic functions/methods as **templates** (`GenericFnTemplate`, L15 / `GenericMethodTemplate`). No substitution active here (`current_type_mapping` empty).
2. **Phase 3** (L830–936): drain `semantic.instantiation_requests`. For each `(param_name, concrete_type_name)` pair, resolve the **string** through a **hardcoded table** (L864–875, misses the `منطقي`/`بوليان` aliases the semantic layer itself has at L2986), then find the TypeVar id via `lookup_generic_function_legacy` by **name**. On success: `instantiation_cache_key` = `"{fn_name}|{id}:{ShahinType:?}"` (L1241–1248, sorted by TypeVar id) → O(1) dedup → enqueue `RequiredInstantiation` (L921) + register node in `instance_graph` (L926–928). On any failure: **`errors.push("Could not resolve concrete types for generic call: {fn}")`** (L933–935) **and the request is dropped**.
3. **Phase 4** (L938–981): implicit `shahin_main` for top-level statements.
4. **Phase 5** (L983–1057): work-queue monomorphization. `pop_front` → `verify_trait_bounds_for_instantiation` (L998, I8.3/I9.3) → swap `current_type_mapping` (L1015) → re-lower the *template* with substitution active → mangle via `mangle_name_from_map` = `"{fn}__{enc}_{enc}"` (mangling.rs L58) → `patch_trait_bound_calls` → **dead edge scan** (L1042–1052) → push MIR.
5. Ends with the **E0.3.1 TypeVar audit → ICE panic** (L1071–1093) if any TypeVar survives to MIR, and unconditional MIR validation (L1095).

Substitution during lowering is `current_type_mapping`-driven: `mir_type_id_of` (L254, TypeVar→concrete or `[M-1]` panic L277) and `map_semantic_type` (L289, TypeVar arm L375–394 — concrete if mapping active, kept as `ShahinType::TypeVar` only when mapping empty, else `[M-1]` panic).

**Terminal finding (the single architectural fault).** The queue is fed by only *one* enqueue site (L921, Phase 3). Lowering never enqueues. But the lowering call path that handles a generic call inside a *generic body* — L2593–2637 — **already computes the correct inner mangled name**:

```
concrete_types = args resolved via semantic.type_of → map_semantic_type   (outer mapping substitutes inner TypeVar args → concrete)
type_mapping   = build_typevar_mapping(fn, concrete_types)   → positional (L1386)
mangled        = mangle_name_from_map(fn, type_mapping)
```

It does **not** consult `instantiation_cache` and **does not** enqueue. Consequences, all now source-verified:

- **Chains fail at the enqueue seam, not at name computation.** The MIR symbol is right; the instance is never created → dangling call symbol.
- **Recursion fails before lowering:** the inner self-call's arg stringifies to `غير_معروف` → Phase 3 drops it with the English error.
- **`add_dependency` is dead by format mismatch, not just by `contains_key`:** cache keys are `الهويه|0:Number`; the edge scan keys on the *mangled* callee `الهويه__ad`. `contains_key(callee)` (L1046) can never match — even for healthy top-level instantiations. `dep_graph_nodes == dep_graph_edges == #instances` always (each enqueue registers a node in both `edges` and `reverse_edges`); `has_cycle` (L1060–1064) is vacuous.
- **Identity divergence:** dedup identity is `fn|sorted(TypeVar:ShahinType)`; symbol identity is `fn__encodings`. Number and Int64 both encode `ad` (mangling.rs L13/L16), so two *distinct* cache keys can share one symbol, while chains can emit a symbol whose key differs.

---

## B. Break-point map: A1–A5 → file:line

| Track | Break point | Mechanism (verified) |
|---|---|---|
| **A1 chain discovery** | `semantic_arena.rs:2963` (TypeVar→`غير_معروف`); `arena_to_mir.rs:876–884` (hardcoded table rejects it); `arena_to_mir.rs:933–935` (error+dropped request); `arena_to_mir.rs:2630–2636` (**the enqueue seam is absent**); `arena_to_mir.rs:1042–1052` (dead edge scan) | Inner generic call resolves to corpus of name-strings only; Phase-3 drops on failure; lowering computes correct mangled name but never enqueues or registers edges. |
| **A2 [M-2] 4096 ceiling** | no counter exists; `stats.cache_misses/instances_created` (L916) are the only throughput counters; `push_back` queue is unbounded (L921, L987) | Decision needed first (see C): what to count, recursion policy, per-compilation scope, diagnostic, safeguard-vs-policy. |
| **A3 untyped-param inference** | `semantic_arena.rs:2757` (`build_param_name_map` only maps params whose *declared* type is `TypeVar`); `arena_to_mir.rs:864–875` (string table); untyped params → Void params at lowering | Untyped = no TypeVar registered = no request contribution even when args are concrete; mixed annotated/untyped not solved; alignment with F7/Void. |
| **A4 trait-constrained inference** | inference path (`semantic_arena.rs:4677–4688`) only counts resolved params; `push_generic_instantiation` bound-check exists for *explicit* map (L2730–2743); `verify_trait_bounds*` at L998/L1181 | Trait obligations are checked *after* a request is fully resolved, never to *drive* resolution; `[E20001]`-style diagnostics absent. |
| **A5 Void leakage** | untyped params/alexander path, operator/assign validation; monomorphization chain itself is **not** the transport (E0.3.1 ICE guards TypeVar; Void is a legal ShahinType and passes through) | Leak source = earlier typing decisions + boundary validators accepting Void, not the MIR queue. |

---

## C. Unified MFC contract (one coherent design)

Core thesis, now positional: **the fault is one seam — "instantiation identity is decided by the semantic layer from name-strings and never re-established at lowering"** — not five independent gaps. A1 fixes it; A2/A3/A4/A5 sit on top or beside it.

1. **C1 — Lowering-driven discovery (A1).** In the L2630 generic-call path: after computing `type_mapping`, derive `key = instantiation_cache_key(fn, type_mapping)` and `mangled = mangle_name_from_map(fn, type_mapping)`; if `key` not in cache → enqueue `RequiredInstantiation` + register node; **register edge `caller_key → callee_key` at the same site** (removes the dead `contains_key` scan). Dedup by `key` is simultaneously the **termination condition** for same-mapping recursion (a self-specialization maps to its own key → no infinite enqueue, mirroring Rust).
2. **C2 — Phase-3 deferral (A1).** `غير_معروف`/typevar-name pairs and empty `param_map` must **not** error and must **not** enqueue (deferred to C1); Phase-3 keeps its error only for genuinely-dropped concrete requests (e.g. unknown struct name).
3. **C3 — Unified identity (A1/A2).** One helper in `mangling.rs` returning both key and mangled name from the *same* sorted TypeVar map, so dedup, symbol emission, and graph edges can never diverge; document the `عدد`/`صحيح64`→`ad` encoding collision as accepted (C-ABI i64) but *identity* stays key-based.
4. **C4 — Cycle policy + ceiling (A2).** Edges with `callee_key == caller_key` are **legal recursion**, not an error. Infinite cross-mapping recursion (new distinct keys each level) is bounded by a compilation ceiling. **Proposal (no constant committed):** count = unique instantiations = `stats.instances_created` (cache misses) for one `generate_mir` run; compile-abort with an Arabic diagnostic at `4096`; policy safeguard, not per-function invariant.
5. **C5 — Untyped inference (A3).** `build_param_name_map` must extend from "declared param is TypeVar" to "all params with matching-arity inference candidates" (concrete arg → param name; typevar arg → defer to C1). Untyped-param functions stop lowering to `Void` alone.
6. **C6 — Trait obligations drive resolution (A4).** Reuse the bound-check in `push_generic_instantiation` for the inference path and emit missing `[E20001]`-style obligations; bounds remain verifiable at Phase 5 (`verify_trait_bounds*`).

---

## D. Real library changes needed (all behavioral, no new public API)

1. `src/arena_to_mir.rs` L2630–2636: enqueue + node/edge registration (C1).
2. `src/arena_to_mir.rs` L933–935 + L876–884: defer, don't drop-with-error (C2).
3. `src/mangling.rs`: unified key+mangle helper; retire the `contains_key(callee)` scan (C3/C1).
4. `src/semantic_arena.rs` L2963: stop stringifying TypeVar to `غير_معروف` (C2); L2757/4677: untyped inference (C5); L2730–2743: inference-path bounds + `[E20001]` (C6).
5. `src/arena_to_mir.rs` L1060–1064: cycle check semantics per C4 (self-edge allowed) + ceiling counter wiring (C4).

Later, separately from the chain: A5 (Void boundary) and the F6 diagnostic cluster (see H).

---

## E. What is test-only solvable

Nothing in A1–A5 is pure test-engineering. Unlike Track B (E16 Core = migrate an existing observable surface), **every MFC item is a real behavior gap**; the honest exit criterion is "test turns green because the behavior changed." The test harness already exists in draft form: `tests/e15_generic_function_semantics.rs` (9/15 today), `tests/e17_type_inference_authority.rs`, `tests/e18_type_system_completion.rs` — plus the committed E16 Core suite as the **regression gate that must stay green**. No draft is edited or committed during investigation; they are promoted to contracts by the implementation phase, not by claim.

## F. Adversarial matrix (current = probes/source at `3b2e018`; expected = post-MFC)

| Scenario | Current | Expected | Track |
|---|---|---|---|
| Direct call `الهويه(42)` | `الهويه__ad`, 1 inst | unchanged | (E16 pinned) |
| Turbofish `الهويه::<عدد>(42)` | ≡ inferred | unchanged | (E16 pinned) |
| Turbofish `::<منطقي>` Boolean seam | dropped → 1 spec (string table miss) | 2 specs | A1 (+F6 seam) |
| Type-aliased concrete `هويه::<صحيح64>` vs `عدد` | key-distinct, same symbol `ad` | identity stays distinct, symbol shared | C3/A1 |
| Chain `أ:ت → ب:ت` (arg is TypeVar) | error `Could not resolve…` + dangling symbol | both instantiations, real edge | A1 |
| Chain A→B→C | fails at first hop | full chain | A1 |
| Self-recursion same type | error, no instance | 1 instance, self-edge allowed, terminates via dedup | A1/A2/C4 |
| Mutual recursion (type-stationary) | error | finite instances; stationary types cost 2 | A1/A2 |
| Mutual recursion (type-growing) | silent/infinite | ceiling diagnostic at 4096 unique | A2/C4 |
| Untyped fn `جمع(10,"نص")` | silent; args accepted | diagnostic (arity/type) — not inference | A3(+F7/F4) |
| Mix annotated+untyped params | not solved | solved | A3 |
| Trait `تحد> تطبيق<ت>` bound violated | only surfaced when a reso-called instantiation; no `[E20001]` | obligation diagnostics at inference | A4 |
| `كائن(ب: بشكل_سطر)` bound via generic impl registry | works when enqueued | unchanged once enqueued | A4(regression) |
| Void-typed expression in operator | leaks into validation (F7) | diagnosed at boundary | A5 |
| >4096 unique instantiations | unbounded queue | compile-abort, Arabic diag | A2 |

## G. A1–A5 dependency graph

```
A1 (chain discovery) ──► A2 ([M-2] ceiling — needs real edges/queue to define "unique")
    │
    └─► (recursion policy folded into A2)
A3 (untyped inference) ──► A4 (trait-constrained — consumes A3's resolved types)
A5 (Void leak)          (independent)
```
Parallel: **A1 ‖ A3 ‖ A5** may run independently; **A2 after A1**; **A4 after A3**. A6 (reclassification, H) is a bookkeeping end-step of the report, not code.

## H. Reclassification matrix (E15/E17/E18, F1–F8)

| Item | Classification | Owning MFC track / disposition |
|---|---|---|
| F1 dead `add_dependency` | implementation bug (dead code) | A1/C3 |
| F2 no `[M-2]`/4096 ceiling | missing feature (policy) | A2/C4 |
| F3 untyped-param inference absent | missing feature | A3/C5 |
| F4 `جمع(10,"نص")` silent | semantic/diagnostic bug | A3 + F6 cluster |
| F5 trait obligations absent | missing feature | A4/C6 |
| F6 turbofish spurious `متغير غير معرّف: عدد` | diagnostic bug (semantic layer) | small semantic-layer cluster *outside* MFC monomorphization (fix when A6 governance opens it) |
| F7 Void leakage | semantic bug (boundary validation) | A5 |
| F8 English `Could not resolve…` | policy (diagnostic language) | A6 policy |
| **E15** (6/15 failures) | feature claim absent from tree (qamar/pilot class); gate report was aspirational | absorbed as *contracts* into A1/F3/F6 tests — NOT pass-by-claim |
| **E17** | inference authority → missing feature | DEFERRED onto A3/A4 |
| **E18** | trait/type-system completion → missing feature | DEFERRED onto A4 + semantic layer |
| **E16** | CLOSED | unchanged; regression gate for every MFC change |

---

### Open questions for the next Director decision (no action taken in this phase)
1. A2 scope confirm: unique-instantiations count, per-`generate_mir` run, abort-at-4096, Arabic diagnostic — approve the *semantics* so the constant is added only in the implementation phase.
2. C4 self-edge recursion policy (legal) vs cross-mapping growth (ceiling) — approve.
3. A4's `[E20001]` obligation diagnostics inside the MFC phase, or split into the later semantic-layer cluster with F6.
4. Keep F6/F8 in the separate semantic-layer/diagnostics cluster (out of MFC) — affirm.
---

## MFC-2 (A2) IMPLEMENTED — 3434d3c-next (committed as MFC-2)

### Approved semantics (Director)
- `4096` = max **unique monomorphization instantiations per one compilation run**, counted on **canonical instantiation identity** (the cache key), NOT queue entries / dep edges / recursion depth / source call count.
- At `instantiation_count >= 4096` reject the next NEW identity with ONE specific diagnostic (once per run). Dedup hits never count and never reject.

### Implementation (src/arena_to_mir.rs)
- `MAX_MONOMORPHIZATION_INSTANCES: usize = 4096` (const, documented).
- Field `instantiation_ceiling_reported: bool` (init false) — single-diagnostic latch.
- Gate `monomorphization_ceiling_allows(fn_key)` — returns false (and emits the Arabic `M-2` diagnostic exactly once) once the cache already holds 4096 unique identities. Callers consult it ONLY on a cache miss.
- Wired into BOTH enqueue (cache-miss) sites:
  1. **Phase-3** (`instantiation_cache.insert` branch) — rewritten to `if dedup-hit { hit } else if ceiling_allows { miss+insert+push+edge }`. On ceiling, the request is fully resolved, so it deliberately falls into NEITHER branch — the legacy `Could not resolve concrete types` error must NOT fire on a ceiling rejection.
  2. **Seam** (`register_generic_call_instantiation` cache-miss branch) — `if !ceiling_allows(fn_key) { return; }` before insert+push+edge (refuses enqueue AND the dependency edge; callee instance does not exist).
- First rejection reported once; subsequent rejections silent (same latch). Count source = `instantiation_cache.len()` = unique identities.

### Tests (tests/mfc_a2_instantiation_ceiling.rs — 3/3)
- `a2_01` — 4097 distinct generic functions each called once: exactly 4096 instances created, exactly ONE ceiling diagnostic naming the limit, the 4097th identity NOT instantiated, no `__unk`, no legacy-resolution-error leak, no ICE. Debug: `instances_created == 4096`, `dep_graph_nodes == 4096`.
- `a2_02` — 4400 identical call sites to ONE fn: 1 instance, no ceiling (pins identity-not-call-count; 4400 kept under the parser per-block iteration guard).
- `a2_03` — small program with 2 instantiations: unaffected, exact counts (no off-by-one).

### Growth-via-type-recursion DoS (a2_04 candidate) — NOT FEASIBLE in current subset
- Array-literal type wrapping (`دالة يكبّر<ت>(س: ت) -> قائمة { [س] }`) hits the **pre-A3** ICE `E0.3.1` (unresolved TypeVar survived to MIR) — the array-literal path does not resolve the boxed type to match the declared `قائمة`. This is a coverage/shape gap (A3/C5 territory), NOT an A2 regression. The A2 ceiling remains the soundness net IF a type-growing chain becomes expressible; the constructible forcing path today is distinct-functions (a2_01).
- Cross-function mutual type-growth is not expressible (frontend define-before-use); self-recursion is type-stationary (A1 a1_04: 1 specialization) — so no unbounded growth is constructible in the current surface; A2 bounds the expressible family of distinct instantiations.

### Regression (all green)
- mfc_a2 3/3; mfc_a1 (A1) 8/8; E16 14/14; e1_or_adv 27/27; e11–e14 24/26/15/24; e032/e033 9/9; e3_g1–g6 + type_safety_closure(37) + system_hardening(115); c_comprehensive / golden_test(9) / cross_pipeline / differential(5) / ice(x2) / test_arena_e2e / test_check / audit_independent / foundation_audit(45) / sh_soundness_audit / test_golden_ownership(11) / c26 / sh_audit_diag(11); **lib 1681/0/7** (matches baseline). Warnings 95 (unchanged).
- Untracked drafts e15/e17/e18/e19 + stale tracked g6–g9/e1_inst still excluded (pre-existing, per baseline notes).

### Next
- MFC-3 (A3): `[E20001]` as a **semantic/inference** diagnostic for unresolved generic args (never MIR) — incl. the partial-inference silent-omission case (`زوج(42)` inside a generic body) and the turbofish-primitive resolver trip. No G4-B/Unknown back door. Hidden inference failures must surface before MIR.

---

## MFC-3 (A3) IMPLEMENTED - committed as fce1f01

GO granted by Director. Approved contract: every generic-call resolution path lands on **EXACTLY ONE** of two terminals —
```
ACCEPT → RESOLVED → MIR
UNRESOLVED → E20018 (coded SEMANTIC diagnostic) → STOP
```
with NO third path (`UNRESOLVED → Unknown → MIR`) and NO unresolved/partial mapping ever reaching ArenaToMir (no E0.3.1 ICE, no fabricated `__unk`, no legacy English "Could not resolve concrete types").

### Code-choice pin (F-A3.1)
`SEM_GENERIC_INFERENCE = ErrorCode::semantic(18)` → **E20018**. Verified after auditing the full render table: 18 is the first number unused in the E2xxxx space (used: semantic 1-13,20-23; type_error 1-17,100-164). Distinct from the colliding E20001 (SEM_UNDEFINED_VARIABLE==semantic(1) AND trait TRAIT_NOT_IMPLEMENTED==type_error(1) both render E20001 — the investigation's proof that E20001 is unusable). Category Semantic; constant added to `diagnostic.rs::error_codes`; emitted via the coded `Diagnostic` channel (mirrors `emit_trait_diagnostic`), Arabic message; never via `self.error` (code: None); never → MIR; E0.3.1 stays a defensive invariant (panic only on unreachable-after-fix substitution bugs).

### Implementation (src/diagnostic.rs, src/semantic_arena.rs, src/arena_to_mir.rs)
- `diagnostic.rs`: `SEM_GENERIC_INFERENCE: ErrorCode = ErrorCode::semantic(18)` (documented, renders E20018).
- `semantic_arena.rs`:
  - `emit_generic_inference_error` — coded `Diagnostic` channel (sets `valid=false`, pushes with `code: Some(SEM_GENERIC_INFERENCE)`).
  - `deferred_typevar_param_count` — counts declared generic params whose PRESENT argument is itself a `TypeVar` (A1's legitimate seam deferral) so a shortfall only beyond that is a genuine unresolved-inference.
  - rewritten inference branch: `param_map.len() + deferred < expected` **OR** `has_invalid_mapping_value` (`خلاء`/`غير_معروف` from Function/Unknown arg) → emit E20018, and the partial/invalid map is **NOT pushed**.
  - type-argument position: generic-arg nodes resolve as TYPES (`resolve_named_type`) instead of value identifiers — fixes the turbofish-primitive trip (`هوية::<عدد>` no longer reports `متغير غير معرّف: عدد`; it RESOLVES → ACCEPT → MIR, 1 specialization).
- `arena_to_mir.rs` Phase-3: full-coverage invariant identical to the seam (`declared_type_param_ids(all→in typevar_map)`); incomplete map `continue`s (refuses enqueue, no legacy error fall-through). Kills the former **E0.3.1 ICE from `خارج<ت>{زوج(42)}`** (partial-in-generic-body).

### Probe results (after both edits)
- `خارج<ت>{زوج(42)}` (partial-in-generic): **ICE gone** — E20018 fires, no `زوج` spec (only `خارج__ad`).
- `زوج(42)` top-level: E20018, no spec. `هوية::<عدد>(5)` turbofish: resolves, 1 spec, no `متغير غير معرّف`.
- `هوية(فرغ())` Void-arg: E20018 (was legacy English `Could not resolve concrete types`); no spec. `داخل(س)` in-generic (TypeVar-deferred): no diag, both specs. `هوية(5)` valid: clean.

### Tests
- `tests/mfc_a3_generic_inference_barrier.rs` — **9/9** (a3_01 fully-unresolved, 02 partial top-level, 03 partial-in-generic-body [the former ICE], 04 turbofish primitive resolves, 05 nested, 06 generic-in-generic deferred, 07 Void-arg, 08 valid unaffected, 09 E20018≠E20001 uniqueness). Asserts: no ICE, no `__unk`, no bogus spec, E20018 present on UNRESOLVED.
- Updated to A3 contract (were old pins): `e16_09` (MIR-level English error → coded semantic E20018); lib `test_i8_3_trait_bound_accepts_valid_impl` (struct-literal Unknown arg → E20018, not an instantiation carry-through, no `__unk`).

### Findings surfaced
- **F-A3.x (pre-existing, NOT fixed here, belongs to owning phase):** struct literals (`نقطة { }`) do NOT resolve to a concrete type in the arena semantic pass → they map to `Unknown` (the `بناء`/`نقطة` undefined-variable errors). A3 correctly blocks them at E20018 instead of pushing an Unknown mapping; making struct literals resolve is the owning component's gap, not A3.
- **E15 (untracked draft, another wing):** baseline 5 failures → 3 with A3 (the turbofish-primitive fix makes identity+turbofish dedup pass). Remaining 3 (`wrong_arity`, `incompatible_explicit_argument`, `two_specs_distinct`) require FULL turbofish plumbing (arity/compatibility/per-type-spec routing) — out of A3 scope; referred to the E15 owner.

### Regression (all green)
- mfc_a3 9/9; mfc_a1 (A1) 8/8; mfc_a2 (A2) 3/3; E16 14/14; e1_or_adv 27/27; e11–e14 24/26/15/24; e032/e033 9/9; e3_g1–g6 + type_safety_closure(37) + system_hardening(115); c4/c30/c33/c34/c35 / cross_pipeline / differential(5) / golden_test / foundation_audit / sh_soundness_audit / ice(x2) / test_arena_e2e; **lib 1681/0/7** (matches baseline). Warnings 95 (unchanged, no new).
- Untracked drafts e15/e17/e18/e19 + stale tracked g6–g9/e1_inst still excluded (pre-existing).

### Next
- MFC-4 (A4): type-recursion growth via array-literal boxed-type coverage gap (the `يكبّر<ت>` DoS candidate blocked pre-A3 by E0.3.1). Make the array-literal path resolve the boxed type to match the declared `قائمة` so the A2 ceiling genuinely bounds type-recursive growth, not just distinct-fn families.
