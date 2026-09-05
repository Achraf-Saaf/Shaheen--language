# Slot B Investigation/Variance Report

**التحقيق المصرّح به أثناء الانتظار — لا تنفيذ لأي كود بعد**
Status: **INVESTIGATION COMPLETE — director GO for presentation (2026-09-05) with §6.3 = Option 1; implementation GO/NO-GO PENDING after Gate B-VAR-01 review**

> **STATUS UPDATE — 2026-09-05:** The implementation referenced by this decision was subsequently executed and committed in `bd43577` as part of G4-A/B + B-VAR-01. The historical "implementation GO PENDING" status is therefore superseded; this document is retained as the decision record for §6.3 / Option-1.
Titre: G4-B-VAR-01 — Structural Generic Substitution in Phase-5 (owner: `arena_to_mir.rs`)
Date: 2026-09-05
Requirement: Director's Variance Review — B1 through B5 + **B-VAR-01 design contract BEFORE any code**.

---

## 0. Executive Summary

The Phase-5 leak that produces the E0.3.1 ICE for generic struct instances is confined to **one exact site**: `arena_to_mir::MirGenerator::mir_type_id_of` passes Struct/Generic/Enum composites through **unchanged** (`sem_tid`, `src/arena_to_mir.rs:324`) while a per-instance `current_type_mapping` is active. Array kinds and direct TypeVar kinds are already substituted (L291, L319-322); composite kinds are not.

B2 is **conclusive**: the canonical recursive TypeVar-substitution operation the mandate requires **already exists** — `semantic::mod::substitute_type_vars_in_type` (`src/semantic/mod.rs:154-217`), a pure by-value function covering Struct, Enum, Generic, Function, Array, Pointer, Ref, Optional, Future, Region, and direct TypeVar. **No new abstraction is needed.** Slot B = wire that existing helper into `mir_type_id_of`'s composite pass-through, identical in spirit to the existing `substitute_array_type` pattern, honoring B3/B5 invariants.

B4's answer: the per-instance identity must be the **semantic node type** (`semantic.type_of(expr_id)` → the per-instance Struct kind recorded by `visit_struct_literal`, `src/semantic_arena.rs:5628`), not a string reconstruction. The `'<'`-name branch (L3251-3256) is a legacy fully-qualified path (effectively dead for parser-produced code) and is **not** the load-bearing identity — it stays only as a canonical fallback.

The B-VAR-01 contract (gate) below defines the exact assertions, invariants, **failure semantics (decided: §6.3 Option 1 pre-check)**, positive/negative acceptance chains (§6.4), and non-goals (§6.5). Awaiting the implementation GO/NO-GO after gate review.

---

## 1. B1 — Phase-5 Trace (from `StructLiteral<...>` to `StructConstruct` → `E0.3.1`)

Trace of an **inner** generic struct literal `علبه<ت> { ... }` inside a generic method body of `علبه<عدد>` (the G4-03/G4-04 scenario).

| # | Step | Location | Behavior |
|---|------|----------|----------|
| 1 | Canonical registry (Phase-1) | `src/semantic_arena.rs` `intern_type` L484 / `generic_structs` | `named_types["علبه"] = Struct("علبه", [x:TypeVar(0), y:TypeVar(0)])`; `generic_structs["علبه"] = [ت:TypeVar(0)]`. Canonical — TypeVar fields. |
| 2 | Outer literal `علبه<عدد>{}` visit | `visit_struct_literal` L5512-5633 | node_generic_args=["عدد"] → per-instance `Struct("علبه",[Number,Number])` interned; `struct_type_args[inst_tid]=["عدد"]` (L5633); **`named_types["علبه"]` intentionally left canonical** (L5629-5632). G4-B makes inner bare `ت` → canonical `TypeVar(0)`. |
| 3 | Generic method call resolution | `src/arena_to_mir.rs` L3672-3700 | `receiver.map{0→Number}` via `struct_type_args[obj_tid]` + `receiver_typevar_for_arg`; same seam `register_generic_call_instantiation` as instance registry; mangled `علبه#اجعل__ad` with map. |
| 4 | Instantiation enqueue / coverage gate | L1039, L1060/1069, L1089-1097, L1721 | A3 [M-3]: full-coverage map required; incomplete → refuse (no partial enqueue). |
| 5 | Lower method body — mapping active | L1207 / L1218 | `self.current_type_mapping = receiver_map` for the body's duration (restored after). |
| 6 | Inner literal `علبه<ت>{}` — semantic | `visit_struct_literal` L5543-5628 | Direct TypeVar base fields substituted (L5605-5610). **Nested composites NOT substituted at semantic level** (e.g. a field of kind `Struct("علبه",[TypeVar(0)])`) — exactly the slip zone; node type set at L5628. |
| 7 | Inner literal lowering | `Node::StructLiteral` arm L3233-3271 | `struct_name="علبه"` (base, from parser L1515) → **no `'<'`** → ELSE branch L3257-3262: `semantic.type_of(expr_id)` = per-instance Struct tid → **`mir_type_id_of` pass-through** → return the TypeVar-containing instance tid. |
| 8 | `StructConstruct` | L3266-3269 | `result_ty` = TypeVar-containing Struct; local typed with it; `Operand::Copy(struct_type_id, place)`. |
| 9 | E0.3.1 boundary | L1262-1284 (panic L1278) | `scan_mir_typevars_detailed` finds the leaked TypeVar ids (probe VERDICT: 4 TypeVars [0] across locals #2/#3, StructConstruct, Use) → ICE. |

**Conclusion (B1):** The unique ownership point is **Step 7 → `mir_type_id_of` composite pass-through (L324)** under an active mapping. The Array branch (L319-322) and the TypeVar-direct branch (L291-311) are already correct; Struct/Generic/Enum composites are the only unsanitized path into MIR. `substitute_array_type` (L334, backstop "non-array positions are out of scope" L367-370) is the deliberately narrow precedent that Slot B extends to **all composite kinds** via the existing canonical helper.

---

## 2. B2 — Abstraction Audit (completed; verdict: **reuse — no new abstraction**)

Checked: `substitute_type_vars_in_type` — `src/semantic/mod.rs:154-217`.

| Kind | Arm | Recursive? |
|------|-----|-----------|
| TypeVar(id) | L156 | map lookup → concrete; **missing key → clone unchanged** (L157) |
| Function(params, ret) | L159 | ✓ params + ret |
| Future(inner) | L166 | ✓ |
| Array(inner, const) | L169 | ✓ inner |
| Pointer(inner) | L172 | ✓ |
| Ref(inner, is_mut) | L175 | ✓ |
| Optional(inner) | L178 | ✓ |
| Struct(name, fields) | L181 | ✓ each field type (nested Struct-in-Struct recurses) |
| Enum(name, variants) | L187 | ✓ each variant field |
| Generic(name, args) | L202 | ✓ each arg (nested generics recurse) |
| Region(inner) | L208 | ✓ |
| TraitObject(name) | L211 | leaf (no TypeVar inside) |
| primitives/other | L215 | clone as-is |

Properties:
- **Pure** by-value: input borrowed, output a cloned new `ShahinType`. No registry writes, no arena mutation → B5 safe at the operation level.
- **Bridge already present** in `arena_to_mir`: `shahin_type_to_type_id` (`semantic_arena.rs:1159`, used at arena_to_mir L295/L344) and `type_id_to_shahin_type_opt` (`semantic_arena.rs:1356`), `shahin_type_of` (L548).
- Missing-key semantics differ from the array precedent: the helper **silently keeps** the TypeVar (L157) whereas `substitute_array_type` **panics E0.3.1 [M-1]** (L349). → Resolved in §6.3/§6.4: **Option 1 pre-check** (explicit fail-loud at the known check point; clone-fallback never relied upon).

Alternative candidates (checked, rejected for the replaced-role or complementary-only):
- `arena_to_mir::substitute_array_type` (L334): array-positions only by contract; not general.
- `arena_to_mir::substitute_elem_typevar_for_instance` (L384): array-literal first-element only; not general.
- `ast_to_mir::substitute_type_params` (L1312) / `substitute_type_vars` (L1353): legacy second-analyzer paths, operating on the old `ast::*` repr, not `ShahinType`; not reachable from the MIR interning loop.
- `semantic::mod::substitute_type_vars_in_type` (L154): **THE canonical operation — reused.**
- `type_inference::pipeline_bridge::resolve_with_solution` (L114), `const_eval::substitute_const_expr` (L159): different phases (inference / const-eval); out of scope.
- `generic_matching::Substitution`: pattern-unification-only (matching direction); untouched.

**Verdict:** reuse `substitute_type_vars_in_type`. No duplication, no new abstraction.

---

## 3. B3 — Invariant Definitions (mandate check with the chosen helper)

Under mapping `{0 → Number}`:

1. `TypeVar(0) + {0→Number} = Number` — helper L156-158. ✓ (already enforced by `mir_type_id_of` L291-296)
2. `علبه<TypeVar(0)> + {0→Number} = علبه<Number>` — Struct arm L181-186 returns `ShahinType::Struct("علبه", [Number, …])`; the direct+Transitively-nested field types all resolve. ✓
3. `علبه<علبه<TypeVar(0)>> + {0→Number} = علبه<علبه<Number>>` — recursion: inner Struct arm runs first, then outer. ✓
4. Canonical registry unchanged — helper never writes `named_types`/`generic_structs`/`struct_type_args`. ✓
5. No `Unknown` fallback anywhere in the substituted result — helper has no `Unknown` injection arm. ✓
6. No TypeVar leak into MIR — resolved by (1)-(3); residual unresolved TypeVar (missing key) STILL fails loudly at E0.3.1 (L1278) — the gate's negative assertion (see §8).
7. No mutation — by-value helper + re-intern only. ✓

---

## 4. B4 — `<` Identity: source of truth

**The string identity is NOT the authority — and largely dead code.**

- Parser produces `Node::StructLiteral { name: <base>, generic_args: ["عدد", …] }` (parser L1515-1521; P1-A tests L4202-4242). The **name carries the base only**; `'<'` never appears in name for parser-produced literals.
- `arena_to_mir` L3233: `struct_name = sym_str(name)` → base → ELSE branch → `semantic.type_of(expr_id)` (**node-type authority**) → `mir_type_id_of`. The `'<'`-branch (L3251-3256: `lookup_type_id_by_name(&struct_name)`, fallback `number_type()`) fires only for legacy fully-qualified spellings (`visit_struct_literal` L5550-5551 keeps the angle-embedded fallback); for those, `lookup_type_id_by_name(base)` returns the **canonical** struct — which, after Slot B's composite substitution, is a *legal* input too (its fields are direct TypeVars → resolved by the same new branch).
- Per-instance identity already exists semantically: `node_type_ids[expr_id]` (`type_of` L3028-3029) → the per-instance Struct kind (L5628) **plus** `struct_type_args[inst_tid]` (L5633). Nothing to reconstruct from strings.

**Decision (recommended, for GO confirmation):**
- Keep the ELSE path (`node type + mir_type_id_of`) as the **primary** identity — it is the cached per-instance semantic view.
- Make `mir_type_id_of` substitute composites → then the node's per-instance Struct becomes concrete on the way to MIR.
- Retain the `'<'`-branch **solely as a canonical fallback** (do not delete; it is harmless today). Optional cleanup: since canonical Struct fields are direct TypeVar(0), and composite substitution now handles them, the branch's behavior becomes consistent rather than wrong.

Rejected alternatives:
- Reconstruct `"علبه<ت>"` strings to look up instances: duplicates state already in `struct_type_args`; string-based identity was the historical cause of last-writer-wins collapse (L5629-5632 comment) — rejected.
- Register per-argument instances into `named_types["علبه<…>"]`: violates B5 and the existing GAP1/G2 design — rejected.
- Using `type_inference` solutions at Phase-5: different authority/phase — out of scope.

---

## 5. B5 — Scope / No-Mutation Guarantee

- Change is **local to Phase-5 member-body lowering**: a new composite arm inside `mir_type_id_of` (after the TypeVar-direct and Array arms), under the existing `if self.current_type_mapping.is_empty() → pass-through` early return (L285-288), so **Phase-2 template collection is byte-for-byte unchanged** (TypeVars still legal there).
- The substituted type is interned via the existing bridge `shahin_type_to_type_id` (L1159) — same mechanism already used for the TypeVar-direct (L295) and array (L344) cases. Interning identical substructures returning an existing tid is fine (structural hash caching); canonical kinds are never overwritten.
- `named_types`, `generic_structs`, `struct_type_args` are **read-only** from Phase-5. Confirmed: no writes to those maps anywhere in `generate_mir` (grep shows writes only in the semantic layer).
- No `Unknown` fallback is introduced; the only failure route remains E0.3.1 (loud).

---

## 6. Proposed Gate: **B-VAR-01** (design contract, BEFORE code)

### 6.1 Contract statement
> At Phase-5, while a non-empty `current_type_mapping` is active, EVERY composite kind (Struct, Generic, Enum — and, by helper recursion, Array/Ref/Optional/Pointer/Future/Function/Region nested inside them) must reach MIR with all TypeVar positions resolved through the mapping. Resolution uses the existing recursive operation `substitute_type_vars_in_type` (`semantic/mod.rs:154`). Instantiation preserves the canonical registry; per-instance identity is the semantic node type + `struct_type_args`, never a reconstructed string.

### 6.2 Assertions (test-level)
1. **A — single-level invariant:** original `علبه<عدد>{…}` literal lowers **without** ICE; `StructConstruct.result_ty` structurally == `Struct("علبه",[Number,…])`; zero TypeVars in local/op. (Today: passes only because the outer instance is already concrete — becomes a positive assertion.)
2. **B — inner TypeVar (G4-03):** method on `علبه<عدد>` whose body builds `علبه<ت>{…}` → lowers WITHOUT E0.3.1; local/StructConstruct/Use carry **no** TypeVar; result == `Struct("علبه",[Number,…])`. (Today: ICE — 4 TypeVars [0].)
3. **C — nested two-level (G4-04):** `علبه<علبه<ت>>{…}` pattern → `علبه<علبه<Number>>` concretized at every depth (B3 triple). (Today: ICE.)
4. **D — template phase unchanged:** with mapping empty (Phase-2), the same literal’s TypeVars remain legal and pass-through (L285 early-return regression guard). No panic, no Unknown.
5. **E — no-mutation:** after A/B/C, `named_types["علبه"]` and `generic_structs["علبه"]` still canonical `TypeVar(0)` fields; a second independent `علبه<ت>` literal produces the identical concrete result (no last-writer-wins).
6. **F — negative (fail-loud):** synthetic mapping `{0→Number}` with a TypeVar(2) inside a composite → E0.3.1 (catch-unwind) — **not** Unknown, **not** silent success, **not** a partial substitute.

### 6.3 Failure semantics — **DECIDED: Option 1 (pre-check). Option 2 rejected.**

Director decision (2026-09-05): the failure contract is **pre-check / pre-scan**, not boundary-catch. Architectural rationale: E0.3.1 must fail **before** deep lowering on an un-instantiated generic type; Phase-5 must not rely on a catch-all recovery at the boundary.

Fixed contract inside `mir_type_id_of` (with active `current_type_mapping`):
1. Reach a Struct/Generic/Enum composite containing a substitutable TypeVar.
2. **First** apply the canonical substitution recursively — `substitute_type_vars_in_type(kind, &current_type_mapping)` (reused helper, `semantic/mod.rs:154`).
3. Then, **before interning/propagation**, verify the substituted result contains **no residual TypeVar** (post-substitution / pre-intern check).
4. If any TypeVar remains unresolvable (missing key) → **explicit E0.3.1 `[M-1]` fail-loud diagnostic at the known check point** (the call-site inside `mir_type_id_of`), printing the unresolved keys — mirroring `substitute_array_type` L349. NO late ICE from the boundary, NO silent Unknown, NO partial intern, NO registry mutation.

**Rejected — Option 2** (let the helper’s clone-fallback L157 leave the TypeVar and rely on the L1278 boundary): treats the symptom at the boundary instead of enforcing the invariant before propagation; gives function-level (not site-level) diagnosis and keeps Phase-5 dependent on a catch-all recovery. Not acceptable.

### 6.4 Acceptance chains (gate success/failure paths)

**Positive chain (PASS):**
```
semantic canonical TypeVar(0)
        ↓
struct_type_args {0 → Number}
        ↓
mir_type_id_of              (active mapping, composite arm)
        ↓
substitute_type_vars_in_type(..., &current_type_mapping)
        ↓
علبه<TypeVar(0)>        → علبه<Number>
علبه<علبه<TypeVar(0)>> → علبه<علبه<Number>>
        ↓
generic identity / MIR type resolution
        ↓
PASS
```

**Negative chain (explicit failure):**
```
unresolved TypeVar (missing mapping key)
        ↓
pre-check  (residual-TypeVar verification before interning)
        ↓
explicit E0.3.1 [M-1] failure at the known check point
        ↓
NO late ICE     (no boundary-catch dependency)
NO silent Unknown
NO registry mutation
NO partial intern
```

### 6.5 Non-goals (frozen)
- No new abstraction; no `semantic/mod.rs` edits; no `named_types`/`generic_structs`/`struct_type_args` writes; no `Unknown` fallback; no parser/lexer; no GAP1; no N02 arity-mismatch work; G4-B’s loud arg diagnostics unchanged; no KPI/evidence rewrites.

---

## 7. Evidence Inventory (committed to conversation, unchanged)

- `tests/gap4_gates.rs` — 11/11 gates green (G0, G4-01..07, N01..N03); helpers `deep_kind`/`structlit_field_strs`/`verdict_phase5` (catch-unwind).
- `tests/gap4_probe.rs` — probe_a/b/d trap E0.3.1 loudly; probe_b VERDICT = "E0.3.1 boundary caught the canonical receiver (slot-B variance trigger)"; probe_c = pre-existing parser limitation (array elements, out of scope). 5 pass / 1 fail(parse).
- Regression `cargo test --lib`: **1705 passed / 0 failed / 7 ignored** — identical to baseline.
- `PLAN_GAP4_TREATMENT.md`, `REPORT_GAP4_INVESTIGATION.md` — prior evidence (untracked).
- G4-B semantic diff (+73/−4 only in `src/semantic_arena.rs`) saved externally; only `src/semantic_arena.rs` modified in the tree (KPI json/md timestamp-only, untouched).

---

## 8. GO Scope & Awaiting Implementation GO/NO-GO

Director decision 2026-09-05: **GO for investigation/presentation of B-VAR-01 only, with §6.3 = Option 1 (pre-check, FIXED; Option 2 rejected).** This is NOT an implementation GO and NOT a commit GO. `arena_to_mir.rs` remains FROZEN until the §6.2 test contract is proven in `tests/gap4_gates.rs` and the director reviews Gate B-VAR-01 itself → then a separate GO/NO-GO for implementation.

Confirmed current tree state: `src/arena_to_mir.rs` **unmodified** (git status shows no diff for it); no commit performed; only `src/semantic_arena.rs` carries the authorized G4-A/G4-B semantic changes; evidence files (PLAN/REPORTs) untracked. The implementation GO must additionally reaffirm §6.5 non-goals and execute §6.2 assertions (including F — synthetic missing-key → explicit E0.3.1 at the pre-check point) before any further variance review.