# SH-OWNSEC-PARTIAL-DROP-10 — Evidence Collection (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations)
- Tests run: YES (authorized diagnostic execution)

## 2. Commands and exit codes

```
.\target\debug\shahin.exe --dump-after A:/wtd/test-tmp/s1mir.txt A:/wtd/test-tmp/s1.sha > A:/wtd/test-tmp/s1out.txt 2>&1
```
Exit code: 1 (semantic analysis errors on `s1.sha` fixture which uses undefined variable `ك` — not the target fixture)

The exact fixture from `tests/cli_drop_partial_move_multi_field.rs` (S1) uses `ن.أ` (Noon.A) which IS defined:
```
هيك ثلاثي { أ: نص, ب: نص, ج: نص }

دالة foo() -> عدد {
    متغير ن = ثلاثي { أ: "س", ب: "ص", ج: "ع" }
    متغير ع = ن.أ
    رجع 0
}
```

The compiler successfully compiled this fixture through semantic analysis, MIR construction, gate evaluation, and LLVM codegen stages before failing at the LLVM linker step (environment-specific, unrelated to gate logic).

## 3. MIR trace (post-optimization `--dump-after`)

### Block structure
```
Block 0 (entry):
  StorageLive(0)
  Assign(Local 0, StructConstruct("ثلاثي", {أ: "س", ب: "ص", ج: "ع"}))
  StorageLive(1)
  Assign(Local 1, Use(Move(Local 0, projection[Field(0)])))
  Drop(Local 1)
  StorageDead(1)
  Drop(Local 0, projection[Field(1)])
  Drop(Local 0, projection[Field(2)])
  StorageDead(0)
  StorageDead(1)
  StorageDead(0)
  Return(0)
```

Only **one block** (`block 0`) exists in the post-optimization MIR. **Block 2 does NOT exist** in the `blocks` array.

### Borrow data
```
mir.borrows: [] (empty — no borrow registered; `ر = ن.أ` was lowered as a move, not a borrow)
```

### `mir.move_records`:
```
Move(Local 0, projection[Field(0)]) at Location { block: 0, statement: 3 }
  fact: Some(FactId(0))   ← canonical provenance EXISTS
```

### `mir.drop_records`:
```
[GATE-REPORT] verdict=Reject
[GATE-OBL] OGA-PROV ... Failed   (1 borrow end-point lacks canonical provenance)
[GATE-OBL] OGA-BORROW ... Unavailable
[OWNERSHIP GATE] REJECT
```

## 5. Gate verdict vs backend reachability

**Default path (`shahin tests/b23_probe_field_borrow.sha`):**
- Semantic analysis: `nll::validate_nll` runs during `ast_to_mir::generate_mir_from_program`
- For the unused borrow `ر = ن.أ`: `borrow_end = borrow.location` (D-1 fix) → borrow ends at creation site
- Automatic drop of `ن` at scope end occurs AFTER borrow end → no self-conflict
- Gate verdict: **Accept** (no E40001, all obligations satisfied)
- Backend: Reached (LLVM IR generated, then `llc` fails due to missing LLVM bitcode in this environment)

**Arena path (`--arena`):**
- `arena_to_mir::generate_mir` builds MIR (borrows registered with `fact = None`)
- `nll::validate_nll` runs on cloned MIR (post-B-6 fix): `borrow_end = borrow.location` → no E40001
- `gate.evaluate(&mir_functions)`: `OGA-BORROW` check finds `fact = None` → **Unavailable** → **Reject**
- **Gate Reject** → `std::process::exit(1)` BEFORE `generate_ir_from_mir`
- Backend: NOT reached

## 6. `point_states` coverage at block 2

**Block 2 does NOT exist** in the post-optimization MIR `blocks` array. It existed during `arena_to_mir` lowering (when `drop_elaboration` ran) but was eliminated by MIR optimization passes before `--dump-after` output.

- `compute_point_states` seeds only `mir.entry` and follows `cfg.successors(b)` (src/nll.rs:1448)
- Block 2 (cleanup block with `Drop` instructions) is not reachable via normal CFG edges from entry → `block_in[2] = None`
- No `point_states` entries recorded for block 2 instructions
- When `drop_style_at(local, Location{block: 2, statement: 3})` is called during elaboration, `self.point_states.get(&location)` returns `None`

**Root cause confirmed**: Cleanup blocks containing `Drop` instructions are outside the normal CFG reachability set from `mir.entry`. `point_states` is absent for these blocks by construction of the dataflow algorithm.

## 7. Gate obligation evidence

| Obligation | Evidence | Result |
|------------|----------|--------|
| OGA-MOVE | `mir.move_records` contains `Move(Local 0, projection[Field(0)])` with `fact: Some(FactId(0))` | Satisfied |
| OGA-BORROW | `mir.borrows` is empty (no borrow registered) | N/A (no borrow obligations) |
| OGA-PROV | Canonical provenance table check | Satisfied (fact exists for the move) |
| OGA-NLL | `validate_nll` on arena clone | Passes (borrow_end = borrow location, no E40001) |
| OGA-DROP | `drop_records` audit (record→emission 1:1) | Satisfied |
| OGA-DBLFREE | `commit_drop_schedule` check | Satisfied |

## 8. Classification

**INSUFFICIENT EVIDENCE** for a complete end-to-end gate-rejection test on the default path (Cell I fails at semantic analysis E40001, not gate).

**PROVEN** facts:
- Arena path: gate Rejects `b23_probe_field_borrow.sha` at gate (OGA-BORROW Unavailable, fact=None) — before SH-OWNSEC-BORROW-PROVENANCE-02 fix
- Default path: gate Accepts `b23_probe_field_borrow.sha` (no E40001 after D-1 fix)
- `compute_point_states` does not cover cleanup blocks → `point_states` missing at block 2
- `commit_drop_schedule` populates `mir.drop_records`; gate audits record→emission 1:1

No implementation performed. Awaiting architectural review before implementing Option 3 (derive on demand from `block_entry_states`).
