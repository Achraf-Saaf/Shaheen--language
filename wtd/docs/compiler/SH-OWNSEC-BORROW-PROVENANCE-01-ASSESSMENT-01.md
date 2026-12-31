# SH-OWNSEC-BORROW-PROVENANCE-01 — Read-Only Assessment

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. BorrowFact creation/consumption

### Creation
- `src/semantic_arena.rs::record_borrow_fact` (line ~3590) pushes a `BorrowFact` and inserts `borrow_fact_ids[source] = fact_id`.
- Two recording paths:
  - **Path A (arena):** `visit_reference_expression` (line 7020) records a fact ONLY when `arena.get(target)` is `Node::Identifier` (line 7038 guard). Projected borrows (`&n.حقل`, target = FieldAccess) are excluded.
  - **Path B (ast):** `maybe_record_borrow_fact_ast` (line 4424) handles both `Identifier` and `FieldAccess` targets and records a fact for both. But Path B is the ast-based path; arena uses Path A.

### Consumption
- `src/arena_to_mir.rs` ~line 5044: `let fact = semantic.borrow_fact_for_node(expr_id);` attaches to `BorrowData.fact`. For projected borrows, this is `None`.
- `src/ownership_gate.rs` OGA-BORROW: `fact = None` → `Unavailable` → verdict `Reject`.

## 3. First provenance-loss point
`src/semantic_arena.rs:7038` — the guard `if matches!(arena.get(target), Node::Identifier { .. })` excludes projected borrows from fact recording on the arena path. This is the single missing piece; the infrastructure (target_tid resolution, kind, span, ty) already handles FieldAccess (as shown by Path B, lines 4440-4475).

## 4. Comparison
- Whole-variable borrow (`&n`): Path A records fact → gate OGA-BORROW Satisfied.
- Projected borrow (`&n.حقل`): Path A skips → fact None → OGA-BORROW Unavailable → Reject. NLL passes (SH-OWNSEC-NLL-ARENA-06). So the only blocker is provenance.

## 5. Recommendation
**IMPLEMENT CANONICAL BORROWFACT GENERATION** — relax the guard in `visit_reference_expression` (line 7038) to also record a borrow fact when `target` is a `FieldAccess` whose object is an `Identifier`, mirroring `maybe_record_borrow_fact_ast` (lines 4440-4475). No change to arena_to_mir (already calls `borrow_fact_for_node`). No change to gate semantics.

## 6. Smallest scope
- `src/semantic_arena.rs` (relax guard + reuse existing FieldAccess handling).
- Tests: arena projected-borrow case should move from Reject (Unavailable) to Accept (if no other gaps); add regression.

## 7. Risks
- Identity: source_id = NodeId(*next_id) (synthetic, as in Path B). Consistent with existing pattern.
- Type resolution: `resolve_place_type_id_ast` already used in Path B; reuse.
- No change to drop scheduling, NLL, or move facts.

## 8. Acceptance criteria (future)
- `tests/b23_probe_field_borrow.sha` on arena: NLL passes (already) AND gate Accepts (currently Rejects).
- No regression in existing tests.
