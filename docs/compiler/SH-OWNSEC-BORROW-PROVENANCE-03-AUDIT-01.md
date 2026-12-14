# SH-OWNSEC-BORROW-PROVENANCE-03 — Post-Fix Integrity Audit (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (plus pre-existing modifications; no Git operations; no builds/tests).

## 2. Change reviewed
`src/semantic_arena.rs::visit_reference_expression` (line ~7020): guard relaxed from `Identifier` only to `Identifier` OR `FieldAccess { object: Identifier }`, with a `target_type_known` (not `Unknown`) check before recording. `record_borrow_fact(id, target, kind, span, ref_tid)` unchanged.

## 3. Identity / binding integrity
- `record_borrow_fact` inserts `borrow_fact_ids[id] = fact_id`, where `id` is the `ReferenceExpression` node id.
- `arena_to_mir` calls `borrow_fact_for_node(expr_id)` with the same `ReferenceExpression` node id → resolves to the recorded fact. (PROVEN BY SOURCE.)
- The `target` stored in the `BorrowFact` is the `FieldAccess` node (for projected) or `Identifier` node (for whole). This preserves the projected place identity.
- `kind` correctly distinguishes Mutable/Shared.
- `ref_tid` = `node_type_ids.get(&id)` or `tid` (the target's type). For projected, `tid` = interned field type. So the Ref type carries the field type. (PROVEN BY SOURCE + test passing.)

## 4. Supported vs unsupported cases

| Case | Supported? | Evidence |
|---|---|---|
| `&x` (whole variable) | Yes | guard Identifier branch; existing tests |
| `&x.f` (single field, x bound ident) | Yes | new guard + type check; test arena_projected_borrow_provenance passes (OGA-BORROW Satisfied, verdict Accept) |
| `&x.a.b` (nested field) | No | outer target is FieldAccess whose object is FieldAccess, not Identifier → guard false → no fact → fail-closed (Unavailable). Not tested. |
| `&x.f` with unknown field type | No | `target_type_known` false → no record → fail-closed. Not tested. |
| `&mut x.f` | Yes | kind Mutable; no dedicated test but same path. |
| `&x` where x not a bound ident (e.g. complex expr) | No | guard false → no fact. |

## 5. Fail-closed verification
- If `target_type_known` is false, no fact is recorded → `borrow_fact_for_node` returns None → `BorrowData.fact = None` → OGA-BORROW Unavailable → Reject. No fabricated fact. (PROVEN BY SOURCE + gate semantics.)
- If `supported_target` is false, same path. (PROVEN BY SOURCE.)

## 6. AST vs Arena semantic compatibility
- Path B (`maybe_record_borrow_fact_ast`) handles FieldAccess targets and records facts with synthetic ids (never consulted by arena). Path A now mirrors the shape handling but uses real node ids. Semantic equivalence: both record a fact for `&x.f` where x is a bound ident. Identity differs (real vs synthetic) but the gate only consults Path A ids, so no mismatch. (PROVEN BY SOURCE.)

## 7. Remaining gaps
- Nested projections (`&x.a.b`) not supported → OGA-BORROW Unavailable. Not addressed (consistent with scope; no silent generalization).
- No test for mutable projected borrow or unknown-type failure path.
- Runtime safety unverified.

## 8. Recommendation
The fix is sound and minimal. Recommended next step: add targeted tests for mutable projected borrow and unsupported (nested/unknown-type) cases to lock the boundary, within a separate authorized scope. No code change needed now.

## 9. Stop
Read-only audit complete; no implementation performed.
