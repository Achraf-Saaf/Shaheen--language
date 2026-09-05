# GAP4 Treatment Plan — Draft for Architectural Review

Status: **SUPERSEDED — G4 Treatment CLOSED.** See the STATUS UPDATE (2026-09-05) below.
Historical plan text (sections 0–7) is retained as the execution record of G4-A/G4-B/B-VAR-01.

> **STATUS UPDATE (2026-09-05) — official Closure / State Update, B-VAR-01 CLOSED**
>
> - **G4-A CLOSED.** `semantic_arena.rs` canonical TypeVar binding in `visit_impl_declaration`
>   (G4-A-1: struct's own canonical params; `trait_name: Some` untouched). Verified G4-01/02/06/07P.
> - **G4-B CLOSED.** `resolve_type_arg_string` + `visit_struct_literal` route through the same stack.
> - **B-VAR-01 CLOSED (director-approved variance → Slot B).** `arena_to_mir.rs` +57 ONLY; consumes
>   the canonical helper `semantic::mod::substitute_type_vars_in_type`; pre-check before intern;
>   fail-loud `E0.3.1 [M-1]`; no new abstraction, no registry writes, GAP1/T1/T2/mangling untouched.
> - **Gate results (pinned):** `tests/gap4_gates.rs` **14/14**; `cargo test --lib` **1705/0/7**
>   identical to baseline. G4-03 (decisive) and G4-04 (nested) concrete with zero surviving TypeVars.
> - **Scope audit:** production diff = `semantic_arena.rs` +73/−4 (G4-A/B, earlier session) +
>   `arena_to_mir.rs` +57 (B-VAR-01). Nothing else touched. `compiler_kpi_week1.[json|md]` diffs are
>   pre-existing timestamp-only churn.
> - **Commit:** Implementation Gate + Closure Gate **PASS** → **Commit GO granted** (2026-09-05).
>   Execution is **PENDING the literal command «نفّذ الـcommit»**. No commit is performed automatically
>   on a GO status. Director's rule: «ابدا» = start work; only «نفّذ الـcommit» executes the commit.
> - **G4-05 = separate INDEPENDENT finding** (generic-call return resolution) — NOT opened here.
>   Full trace: `REPORT_G4_05_GENERIC_CALL_RETURN.md`. It converges on the `struct_type_args`
>   string-level registry (raw template args) consumed at 4 sites; ownership decision pending
>   (touches the GAP1 call-site/registration boundary → new lane or GAP1 lane, director's call).
> - **Explicitly NOT opened:** parser array-element grammar (`probe_c`), `c3_probe_blockcount`
>   (E0425 full-`cargo test` blocker), N02, generic-call return resolution.
> - **Remaining-lane ordering (proposal, see `REPORT_G4_05_GENERIC_CALL_RETURN.md` §7):**
>   decision on G4-05 ownership → G4-05 treatment as ONE front → parser grammar lane →
>   C3-blocker lane → then re-run full `cargo test`.

---

## 0. Design decision (locked by the Existing Abstraction Audit)

**Reuse the existing binding abstraction (`type_param_stack`). Create NO new abstraction.**

Evidence that settles it:
- `type_param_stack: Vec<HashMap<SymbolId, TypeId>>` already exists (`semantic_arena.rs:317`).
- `resolve_named_type` already consults `type_param_stack.last()` before falling through to
  `type_name_to_kind` (`semantic_arena.rs:3265-3272`). The lookup mechanism exists today.
- The entire Phase-3/5 pipeline already keys on the **canonical** struct TypeVar id:
  `generic_structs["علبه"] = [(name=ت, type_var=0)]` (`semantic_arena.rs:2264+`), and
  `typevar_map` is built from that same `info.type_var` (`arena_to_mir.rs:1060,1069`), producing
  `current_type_mapping = {0: Number}` (`arena_to_mir.rs:192`).
- `generic_matching::Substitution` (`generic_matching.rs:52`) belongs to pattern unification only
  (trait/impl matching path). It is NOT connected to `current_type_mapping` nor `type_param_stack`.
  It stays untouched.
- Passing `current_type_mapping` (a `HashMap<usize, ShahinType>` owned by Phase-5) into the
  semantic resolver is explicitly forbidden (creates Phase-2→Phase-5 coupling).

Therefore: **G4-A reuses canonical TypeVar ids via `type_param_stack`, and G4-B feeds the SAME
stack into string-argument resolution.** No new type, wired, or global registry is introduced.

---

## 1. G4-A — Canonical TypeVar binding

Goal: inside an inline struct method body, the name `ت` must resolve to the SAME canonical
`TypeVar(0)` that the struct declaration, the receiver instantiation, and `current_type_mapping`
use — never to a freshly minted id.

### 1.1 Why the divergence exists (mechanism, code-proven)

1. `convert.rs:43-57` ("Second pass: emit ImplDeclarations for inline struct methods"): for
   `هيكل علبه<ت> { داله ... }` the converter emits a SEPARATE
   `Node::ImplDeclaration { type_name, trait_name: None, generics: <copy of the struct's type_params>, ... }`
   (`convert.rs:49,54`). The struct's own `ت` is re-submitted on the impl node.
2. `visit_struct_declaration` extracts `ت` → **id 0** (canonical) and records it in
   `generic_structs["علبه"]` (`semantic_arena.rs:3755,3778`). Its `type_param_stack` scope is
   pushed at `semantic_arena.rs:3793` and popped at `semantic_arena.rs:3815` — **before any method
   is visited**, so it never reaches the method body.
3. `visit_impl_declaration` (`semantic_arena.rs:4096-4110`) extracts the impl's OWN generics —
   which are the SAME `ت` — through `extract_generic_param` (`semantic_arena.rs:3126-3133`, burns a
   fresh id from the global `next_type_var` at `semantic_arena.rs:365`). It binds
   `impl_type_params[ت] → TypeVar(1)` and pushes it (`semantic_arena.rs:4110`).
4. The method body `س: ت` annotation therefore resolves via `resolve_named_type` to the FRESH
   `TypeVar(1)`, while the receiver-driven pipeline keeps `current_type_mapping = {0: Number}`.
   Any body node touching that TypeVar hits the E0.3.1 [M-1] ICE (`arena_to_mir.rs:303`).

### 1.2 The change (surgical, `semantic_arena.rs` only)

In `visit_impl_declaration` (`semantic_arena.rs:4096-4110`), for the **`trait_name.is_none()`**
case only (inline struct methods), build the method-envelope scope from the struct's OWN canonical
bindings instead of a fresh re-extraction:

- Look up `generic_structs[struct_name]`; for each entry `(name, type_var)` bind
  `impl_type_params[name] = intern_type(ArenaTypeKind::TypeVar(type_var))` — i.e. the canonical id
  **0**, via the existing by-value interner, so it produces the SAME TypeId the struct fields use.
- Only names NOT present in the struct's canonical registry (a genuine method-local generic) fall
  back to `extract_generic_param` (fresh id). This is the anti-aliasing rule, see 1.4.
- `trait_name.is_some()` (first-class trait impls) is untouched — that is GAP1 machinery territory.

No change to `visit_struct_declaration` scope lifetime (L3793/3815 stays as is — struct *fields*
still see the struct level; the pop before methods is fine because the impl now carries it).

### 1.3 Exact push point and non-leakage

- Push: in `visit_impl_declaration`, immediately before the `for &m in methods { visit_node(..) }`
  loop (currently `semantic_arena.rs:4131-4133`), using the existing stack push at L4110.
- Pop/restore: the EXISTING restore frame at `semantic_arena.rs:4138` already restores
  `type_param_stack` and `current_impl_self` per impl visit. The change only alters the *contents*
  of the frame, not its lifetime. No new global state.
- Non-leakage proofs: (a) the push is scoped to one impl node's frame; sibling structs/methods get
  their own frames; (b) nested scopes (inner fn/closures in the body) push their own frames on top
  and restore — the canonical entry stays below, still resolvable, restored after; (c) a method
  with its own generic pushes ABOVE the canonical entry, shadows by name, distinct id.
- The SAME struct name can only produce inline impl frames while that name is on the stack of
  visited impls — no cross-struct contamination.

### 1.4 Identity invariants (restated, must hold post-change)

- **INV-G4-1**: Two genuinely distinct type parameters keep distinct TypeVar ids. Canonical reuse
  is allowed ONLY for a name that IS the struct's own canonical param (`trait_name: None` + name
  present in `generic_structs[struct_name]`). A method-local `ن` is never merged into `ت`.
- **INV-G4-2**: No aliasing between the struct TypeVar and any value-level inference variable.
  Unannotated value params still call `visit_function_parameter` (L4074); the change does not
  reuse those ids for type params.
- **INV-G4-3**: The scope frame is created and destroyed within one impl visit
  (`semantic_arena.rs:4110/4138`); leaked frames are a test failure (see G4-N02).
- **INV-G4-4**: `next_type_var` is never reset; the "id 0 == id 1" workaround never exists;
  the "if id==1 then treat as id==0" fallback never exists.

### 1.5 Who touches what

- Edit: `semantic_arena.rs` only (the binding computation inside `visit_impl_declaration`).
- Read-only anchors: `convert.rs:43-57`, `generic_structs` registry, `extract_generic_param`.

---

## 2. G4-B — substitution-aware type-argument resolution

Goal: `resolve_type_arg_string` resolves string-typed type arguments (`"ت"`, `"علبه<ت>"`,
`"علبه<علبه<ت>>"`) through the SAME binding G4-A establishes, and never silently degrades an
unresolvable generic into `Unknown`.

### 2.1 Call-site inventory (complete)

- `semantic_arena.rs:3212` — definition.
- `semantic_arena.rs:3240` — internal recursion for nested `علبه<ت>` args.
- `semantic_arena.rs:5538` — the ONLY external caller, in `visit_struct_literal` (inner struct
  literal fields). Nothing else calls it. G4-B scope is exactly this path.

### 2.2 Resolution rules (same abstraction as G4-A)

After G4-A, during a method body `type_param_stack.last()` binds `ت → TypeVar(0)`. The resolver:

1. **`"ت"` (bare param name)** — consult `type_param_stack.last()` (same lookup as
   `resolve_named_type`). If bound to `TypeVar(0)`, return `intern_type(TypeVar(0))`. No Unknown.
2. **`"علبه<ت>"`** — decompose base + args. If the base resolves to a registered generic struct
   and every arg resolves to a concrete kind or a bound TypeVar, create
   `Struct(علبه, [TypeVar(0)])` normally (existing recursion at L3240 now re-enters the bound
   `ت`). The produced instance is template-level (TypeVar-bearing) and legal; see G4-C for the
   per-instance materialization.
3. **`"علبه<علبه<ت>>"`** — same rule recursively; depth is unconstrained, each level must resolve
   or fail per 2.3.
4. If the base name has no generic struct registration and is not a known type name
   (malformed/non-declared), the current fallback produces `Unknown` **silently**. That is banned.

### 2.3 No-silent-Unknown contract (G4-N03)

If a string type-argument cannot be resolved after the stack consultation:
- It is recorded as an explicit unresolved-arg diagnostic (semantic error channel, loud).
- The node type is set to a **TypeVar marker** (the canonical id if the name is a struct param,
  else the fresh id) — so at Phase-5 the E0.3.1 [M-1] boundary fires loudly IF the value is
  actually consumed, and the semantic diagnostic already explains why.
- `ArenaTypeKind::Unknown` is never produced *as a success* for a generic-relevant arg.
- "Unknown-as-success" never counts as PASS in any gate.

### 2.4 Who touches what

- Edit: `semantic_arena.rs` only (`resolve_type_arg_string` at L3212-3250 and its caller
  `visit_struct_literal` at L5538 to route through the stack state).
- No parser/lexer/canonicalization changes (array-element grammar limitation stays out of scope).

---

## 3. G4-C — Integration proof

### 3.1 The canonical chain (single instance, single map)

```
struct decl  : generic_structs["علبه"] = [(ت, TypeVar(0))]
receiver     : outer literal `علبه<عدد>{القيمه: ي}`  → `typevar_map = {0: Number}`  (arena_to_mir.rs:1007-1094)
enqueue      : RequiredInstantiation.typevar_map preserves {0: Number}              (arena_to_mir.rs:35-38)
Phase-5      : current_type_mapping = {0: Number}                                   (arena_to_mir.rs:192)
G4-A body    : `ت` annotation binds → canonical TypeVar(0)
body usage   : `ارجع س` (س: ت) → node kind TypeVar(0)  →  mir_type_id_of → number       (arena_to_mir.rs:291-296)
```

After G4-A + G4-B, `س: ت` inside the method produces TypeVar(0), which is a key in
`current_type_mapping` → resolves to `Number`. Probe E already proves the receiver->mapping arm;
G4-01/G4-02 prove the body arm end to end.

### 3.2 Nested / internal literals path

The inner literal `علبه<ت>{القيمه: س}` at Phase-2 is a template-level instance carrying
`TypeVar(0)` fields (G4-B). At Phase-5 the lowering of `Node::StructLiteral`
(`arena_to_mir.rs:3233-3272`) takes the `<`-name branch (L3251): it does **by-name** lookup of
`"علبه<ت>"` (miss — TypeVar args are never registered) and falls back to `number_type()`
(L3255). Separately, `mir_type_id_of` passes Struct kinds through unchanged (L324), and its own
doc comment (L317) states array-positions only ("not a general TypeVar substitution for other
composite kinds").

**Static evidence of the propagation gap (for the conditional slot, NOT opened silently):**
- `arena_to_mir.rs:324` — Struct/Generic kinds are returned as-is under an active mapping.
- `arena_to_mir.rs:3255` — the `<`-branch fallback silently yields `number_type()` on a miss.
- The correct result (`StructConstruct` typed `علبه<عدد>`, fields substituted) requires either
  (a) structural Struct/Generic substitution in `mir_type_id_of` under an active mapping
  (a `substitute_struct_type` mirror of `substitute_array_type`, L334), or (b) routing the inner
  literal through `type_of` + that structural substitution.
- **Decision rule**: this is pre-identified; it opens ONLY if gate **G4-03** (inner literal →
  `علبه<عدد>`) fails with the concrete instance evidence, and then ONLY with director approval as
  a plan variance (never a silent expansion). If G4-03 passes without it, `arena_to_mir.rs` stays
  frozen.

### 3.3 Evidence record for the G4-C report

For every gate: probe input, node-type dump at Phase-2, MIR type of the affected local +
StructConstruct `result_ty`, errors array, and the before/after canonical-id trace
(`semantic_arena.rs` print + `current_type_mapping` keys at Phase-5).

---

## 4. File budget

| File | Status | Justification |
|---|---|---|
| `src/semantic_arena.rs` | **EDIT** (G4-A binding, G4-B resolver) | the abstraction and its consumption live here |
| `src/arena_to_mir.rs` | **FROZEN** — conditional slot B (see 3.2) | opens only on G4-03 instance evidence + approval |
| `src/generic_matching.rs`, GAP1 seams, T1/T2, `register_generic_call_instantiation`, `receiver_typevar_for_arg`, mangling, `declared_type_param_ids`, E0.3.1 boundary | FROZEN | zero touch |
| parser / lexer / canonicalization, `convert.rs` | FROZEN | grammar limitation (array elements) stays out |
| `tests/` gap4 gates (new untracked file) + `tests/gap4_probe.rs` | evidence only | no commit, removed only at approved milestone transitions |

No edits outside `semantic_arena.rs` in G4-A/G4-B. No new production file.

---

## 5. Negative + regression matrix

### 5.1 Positive gates

| Gate | Shape | Expected |
|---|---|---|
| G4-01 | `علبه<عدد>` receiver; method param `س: ت`; body `ارجع س` | PASS: no ICE; MIR local `Number`; no TypeVar leak |
| G4-02 | G4-01 + `متغير م داخلي: علبه<ت>` annotated local | PASS: local typed `علبه<عدد>`; fields `Number` |
| G4-03 | G4-01 + inner literal `علبه<ت>{القيمه: س}` | PASS: inner StructConstruct `علبه<عدد>` (drives conditional slot B, 3.2) |
| G4-04 | nested `علبه<علبه<ت>>` in annotation and literal | PASS: full depth resolved, no Unknown |
| G4-05 | method chain `داخلي.احصل()` through the above | PASS: call returns `Number` |
| G4-06 | identity: two structs `علبه<ت>` and `صندوق<ن>` interoperate | PASS: distinct canonical ids, no cross-use |
| G4-07 | identity: method-local generic name distinct from struct param | PASS: fresh id preserved, never aliased to canonical (cf. INV-G4-1) |

### 5.2 Negative gates

| Gate | Shape | Expected |
|---|---|---|
| G4-N01 | param_map incomplete (missing declared param) | loud (semantic/E20018 or M-1 boundary) — never silent, never partial instance enqueued |
| G4-N02 | scope leak: sibling impl/method sees the canonical frame | FAIL-by-test (frame must be restored; L4110/4138) |
| G4-N03 | malformed/undeclared generic arg string | explicit diagnostic + loud marker — **no silent Unknown**, never counted as PASS |

### 5.3 Regression (all must stay green)

GAP1 11/11 per-commit gate; F-G-MVP; F-C; I4; M-H; E1-INST-3; full `cargo test --lib`
(expected 1705/0/7). Updated wave recorded in `compiler_kpi_week1.json` ONLY if already-dirty
state is not further fouled; otherwise reported in the G4-C note.

### 5.4 Wrap rules

- No ICE anywhere in the matrix.
- No silent-Unknown anywhere generic-relevant.
- G4-06/G4-07 guard accidental aliasing between struct TypeVar and method-local generic.

---

## 6. Explicit boundary (never silent, never expanding)

1. Any failure in `registration` / `receiver` instantiation (how the call-site builds `typevar_map`,
   how the instance is enqueued, how `declared_type_param_ids` is derived) **belongs to GAP1**.
   If G4 work uncovers one, we do NOT fix it here: we stop, record it as a GAP1 dependency finding,
   and re-open that lane through the director.
2. Any failure AFTER the canonical `param_map` has reached the body (binding, string resolution,
   body lowering, struct-field substitution) **belongs to GAP4**.
3. The boundary line is a single decision point, not a judgment: if the fix under G4-A/B would
   alter a GAP1 registration/mangling/instantiation artifact, stop — do not silently expand GAP4.
4. New dependencies are surfaced as findings with the concrete trace and the proposed owner
   (GAP1 / GAP4 / new); opening a new lane waits for director approval.

---

## 7. Execution order (identity first, then strings)

1. **G4-A only** — implement the canonical binding inside `visit_impl_declaration`
   (`semantic_arena.rs:4096-4110`). Run G4-01/G4-02/G4-06/G4-07 + regression. No G4-B yet.
2. **G4-B only** — `resolve_type_arg_string` + `visit_struct_literal` route through the same stack
   (`semantic_arena.rs:3212,5538`). Run G4-01..G4-05 + G4-N01..N03 + full regression.
3. **G4-C report** — evidence record, boundary sweep, updated KPI line if unrestful, and the
   G4-03 result that either keeps `arena_to_mir.rs` frozen or requests the pre-scoped variance.

No commit at any of these steps without explicit approval. No `arena_to_mir.rs` edit before the
G4-03 evidence + approval.

Verify: `cargo test --lib` (env per setup recipe), gates under `tests/`, then full `cargo test`
once the untracked `c3_probe_blockcount.rs` blocker is resolved (out of GAP4 scope).