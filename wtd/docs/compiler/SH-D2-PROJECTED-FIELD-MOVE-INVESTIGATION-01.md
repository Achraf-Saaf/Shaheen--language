# SH-D2 — Projected-Field Move Investigation

## 1. Branch / HEAD / status
- Branch: `milestone/i9.3`, HEAD `df1efa2` (plus pre-existing working-tree modifications, untouched).
- No Git state changes performed.

## 2. Minimal reproducible fixture
`tests/b23_probe_move.sha`:
```
هيك ل م { حقل: نص ، حقل2: نص }
دالة foo() -> نص {
    متغير ن = م { حقل: "أ" ، حقل2: "ب" }
    رجع ن.حقل
}
```
Commands:
- `shahin tests/b23_probe_move.sha` (default): semantic Accept, gate Accept (`verdict=Accept` with `--dump-gate-report`), MIR returns `Move(TypeId(7), Local{0, [Field(0)]})`, then fails at LLVM: `bitcast { i8*, i8* } %0.[Field(0)] to i8*` / `'%0' defined with type 'ptr' but expected '{ ptr, ptr }'`. Exit 1.
- `shahin --arena --dump-gate-report tests/b23_probe_move.sha`: arena_to_mir rejects at lowering: `خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم...`. Exit 1, never reaches gate/LLVM.

## 3. Traced path
- Semantic: `lower_consuming_expression` (ast_to_mir.rs) detects a `MoveFact` for the projected `FieldAccess` and, via `projected_move_place`, emits `Operand::Move(field_ty, Place{base, [Field(idx)]})` with a `MirMoveRecord` (canonical provenance). Partial-move handling keeps base local out of `moved_locals` so remaining fields still drop.
- Default MIR: function terminator `Return { value: Some(Move(TypeId, Local{0,[Field(0)]})) }`. Drop records include whole-local drop of `ن` (retired as unreachable after the move? recorded as `Unreachable` in the dump).
- Ownership gate (default): Accept — move fact present, canonical provenance satisfied.
- Arena MIR: `consuming_transfer` (arena_to_mir.rs) detects `source_is_projected` (FieldAccess rooted at an identifier that is not a type) and pushes a lowering error, returning the operand unchanged. Fatal before executable generation, not bypassable by `--force`. This is the documented B-2 boundary.
- Backend (default): `mir_to_ir::place_to_string` formats a projected place as `"%{local}.{:?}"` → `"%0.[Field(0)]"`, which is not valid LLVM IR. `operand_to_string` calls `place_to_string` for `Copy/Move` operands, so a returned projected move (and any projected-place operand) emits the debug-formatted projection. `emit_field_address` exists for field *stores* but is not used on the read/operand path.

## 4. Root cause
The default path's backend (`mir_to_ir`) has no lowering for a projected place used as an operand value. It stringifies the projection instead of emitting getelementptr + load. This is a backend codegen defect (D-2), not an ownership or MIR-invariant defect: the MIR is well-formed (gate Accept, drop schedule handles partial move), but the backend cannot materialize a field read from an aggregate local.

Arena's rejection is an intentional unsupported-operation boundary (B-2): `arena_to_mir` conservatively refuses all projected moves because its drop/null model targets whole locals. This is a design boundary, not the same defect.

## 5. Interaction with partial moves / drops / provenance
- Partial-move state: handled by `projected_move_place` (base removed from `moved_locals`; drop schedule expands struct drop field-by-field and skips moved fields). Gate UAM treats the projected move as a real move. No change needed.
- Drop scheduling: `commit_drop_schedule` runs after borrow_check on the default path; drop records for the moved field are retired as `Unreachable`. Already correct.
- Provenance: move fact present; gate Accept. Unchanged.
- Backend change is codegen-only and does not alter any of the above.

## 6. Intended behavior from tests/contracts
- `tests/cli_partial_move_verdict_cells.rs` pins default-path partial-move verdicts (move field A then read field B → Accept) through the real binary; these exercise the gate, not full exe generation.
- `tests/e2_c8_move_field_a_read_field_b` (arena-based) expects Accept but currently fails because arena rejects projected moves (B-2) — a known, separate boundary, not D-2.
- No contract requires arena to support projected moves; owner decision pending (B-2/B-3/B-4 remediation).

## 7. Smallest safe implementation scope (for a future authorized fix)
- Modify `mir_to_ir::operand_to_string` (and, if needed, the return-value path) so that a `Copy`/`Move` operand whose place has a pure `Field` projection is materialized via the existing `emit_field_address` helper followed by a `load` of the resolved field type, returning the load register instead of the debug-formatted projection.
- Resolve the field type by walking the base local's `ShahinType::Struct` fields through the projection, mirroring `emit_field_address`.
- Do not change `place_to_string`'s simple-local behavior (used widely for destinations); only the operand read path.
- Ensure sret/return paths use the materialized register (they already call `operand_to_string`).
- No changes to ownership, drop schedule, provenance, or arena lowering.

## 8. Required regression tests
- A default-path fixture that moves/returns a projected field and compiles through `llc` (exit 0, no `bitcast ... [Field(...)]`).
- A test that the produced LLVM IR contains a valid `getelementptr`/`load` for the field and no `%N.[Field(K)]` token.
- Non-regression: existing partial-move verdict cells (`cli_partial_move_verdict_cells`) remain green.
- Do not weaken or remove the arena's projected-move rejection (B-2 boundary).

## 9. Explicit exclusions
- Do not implement arena projected-move support (B-2) in this fix.
- Do not change drop-schedule, `commit_drop_schedule`, provenance, or gate acceptance.
- Do not fix D-1 or any borrow-check issue.
- Do not claim runtime safety from successful compilation/LLVM generation alone.

## Conclusion
Root cause established: backend codegen defect in `mir_to_ir` (projected-place operand not materialized). Smallest safe scope is the operand read path only. Arena's rejection is a separate, intentional boundary.
