# AO-SH-OWNSEC-S6-PROJECTION-GUARD-01 — Conservative Projection-Move Rejection

**Investigation ID:** AO-SH-OWNSEC-S6-PROJECTION-GUARD-01
**Authority:** Chief Architect
**Decision:** OPTION A APPROVED — conservative rejection of unsupported projected moves
**Parent:** AO-SH-OWNSEC-S6
**Supersedes:** the read-only projection diagnosis/investigation phase
**Status:** IMPLEMENTATION COMPLETE — EVIDENCE SUBMITTED — AWAITING CLOSURE REVIEW
**Date:** 2026-10-10
**Repo toplevel:** `A:/wtd`  •  **CWD:** `A:/wtd/wtd`  •  **Branch:** `milestone/i9.3`

---

## 1) Objective (as ordered)

Reject projected moves that the current Arena MIR/drop model cannot represent safely,
**before executable code generation**, through the **existing** diagnostic mechanism, and
without silently treating a projected move as `Copy`. Preserve whole-local moves and valid
non-projected cases. Add focused regression coverage that asserts the compilation verdict and
the absence of executable generation. No projection-aware move/drop elaboration, no new
`MirMoveRecord` projection state machine, no legacy `ast_to_mir` change, no Scope 2/Scope 1
changes, no `--force` changes, no unrelated refactors.

---

## 2) Preservation state (final, measured)

| Item | Value |
|---|---|
| HEAD | `7642a685245effb5ac69594dc9ac4ac165b52bfe` |
| Branch | `milestone/i9.3` |
| Toplevel | `A:/wtd` |
| `git status --porcelain` entries | **216** |
| staged entries | `0` |
| `git stash list` | 2 (pre-existing; untouched) |

**External activity note (not mine).** At AO kickoff the checkpoint recorded HEAD
`7d0ac19f06b64c7a2d0da6d438fcfb022169f189` with 243 porcelain entries (38 staged). During this
operation the reflog shows two external commits landed on `milestone/i9.3`
(`7d0ac19 → 9f5fd3b → 7642a68`, titled `D2 (AO-07-R1): … semantic_arena::result_type_for_operator …`).
Those commits are external to this task and consumed the previously-staged entries, which is why the
porcelain count is now 216 and staged is 0. **This operation performed no `commit`, `reset`,
`clean`, `restore`, `checkout`, or `stash`** — the reduction is accounted for entirely by the external
commits. The 11 worktree deletions present (`docs/phase2_*.md`, `src/associated_types/*`,
`src/trait_solver/*`, `src/type_inference/c333_tests.rs`) are pre-existing milestone state and were not
touched by this task.

---

## 2.1) Baseline discrepancy note (honesty)

The AO kickoff recorded `HEAD = 7d0ac19…` and `243` porcelain entries. At report time the tree is at
`HEAD = 7642a685…` with `216` porcelain entries and `0` staged, because of the external commits above.
No preservation invariant of this task was violated (nothing was reset/cleaned/restored/stashed by this
operation), but the kickoff baseline numbers are **stale** and are restated here so closure review is not
misled.

---

## 3) Changed files

| File | Nature | Notes |
|------|--------|-------|
| `wtd/src/arena_to_mir.rs` | modified | Guard in `consuming_transfer` (lines 1018–1085), method `&self`→`&mut self`, new `arena: &Arena<Node>` parameter, 6 call sites updated |
| `wtd/src/ownership_gate.rs` | modified (untracked file) | `golden_drive` refactored to delegate to new `golden_drive_ex` (returns errors); target test rewritten; 6 new focused tests |
| `wtd/docs/compiler/SH-OWNSEC-S6-PROJECTION-GUARD-01.md` | new | This report |

Files **not** modified by this task: `src/ast_to_mir.rs` (legacy pipeline — grep for the guard/diagnostic
returns nothing), `src/semantic_arena.rs` (any temporary probe was fully reverted; `git diff` on it is
empty), `src/mir_to_ir.rs` (pre-existing uncommitted milestone changes only), and the two prior reports
`SH-OWNSEC-S6-CLOSURE-REVIEW-01.md` / `SH-OWNSEC-S6-PROJECTION-DIAGNOSIS-01.md` (left intact).

---

## 4) Exact guard location and code

**Location:** `wtd/src/arena_to_mir.rs`, method `ArenaToMir::consuming_transfer` (line 1018), guard at
lines **1044–1067**.

```rust
fn consuming_transfer(
    &mut self,
    arena: &Arena<Node>,                 // NEW parameter (this change)
    mir: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
    source_node: NodeId,
    op: Operand,
    block: BlockId,
    statement: usize,
    terminal: bool,
) -> Operand {
    if let Operand::Copy(ty, ref place) = op {
        if let Some(fact) = semantic.move_fact_for_node(source_node) {
            // AO-SH-OWNSEC-S6-PROJECTION-GUARD-01 (Option A — conservative rejection)
            // ... A projected source (a.b, a[i], nested) at a transfer host cannot be
            // lowered soundly: the FieldAccess/Index lowering materializes the projected
            // read into a fresh temp local, so any flip would record/null the temp
            // instead of the projected origin, and a later root drop would re-destroy
            // the moved-out sub-place (R2 double-free).
            let source_is_projected = match arena.get(source_node) {
                Node::FieldAccess { object, .. } => match arena.get(*object) {
                    Node::Identifier { name, .. } => {
                        self.semantic().lookup_type_id_by_name(&self.sym_str(*name)).is_none()
                    }
                    _ => true,
                },
                Node::IndexExpression { .. } => true,
                _ => false,
            };

            if source_is_projected || !place.projection().is_empty() {
                self.lower_errors.push(format!(
                    "خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم في نموذج الملكية الحالي (العقدة {})",
                    source_node.0
                ));
                return op;               // do NOT flip to Move, do NOT create MirMoveRecord
            }

            mir.add_move_record(MirMoveRecord { place: (*place).clone(), ty, location, terminal, fact: Some(fact) });
            return Operand::Move(ty, (*place).clone());
        }
    }
    op
}
```

Call sites updated to pass `arena` (all already had `arena` in scope):
`arena_to_mir.rs:4177, 4225, 4547, 5228, 6642, 6752`.

### Why the projection check keys on the **source AST node**, not the operand place

For `متغير ط = ن.حقل;`, the `FieldAccess` rvalue is lowered by materializing the field read into a
**fresh temp local**, so the operand arriving at `consuming_transfer` is
`Operand::Copy(temp_local, projection = [])` — an **empty** projection. A guard keyed only on
`place.projection()` is therefore inert (this was empirically established with a temporary probe:
`consuming_transfer src=8 proj_len=0 has_fact=true`). The reliable discriminator is the **source node**:
the move fact is keyed to the `FieldAccess`/`IndexExpression` node, and `arena.get(source_node)` exposes
that shape.

---

## 5) Control-flow / diagnostic evidence (rejection is real and non-bypassable)

1. `ArenaToMir::generate_mir` returns `(Vec<MirFunction>, Vec<String>)`; `lower_errors` is drained into
   the returned error vector at `arena_to_mir.rs:2243` (`errors.extend(self.lower_errors.drain(..))`).
2. `main.rs:1471–1491`: after `generate_mir`, `let mir_errors = arena_mir_errors;` and
   `if !mir_errors.is_empty() { … println! … std::process::exit(1); }`.
   This exit is **unconditional** (not gated on `use_force`) and occurs **before** MIR validation, IR
   lowering, and executable emission.
   - Contrast: semantic (`sema.diagnostics`) errors are gated by `if !use_force` (main.rs:1351), i.e.
     `--force`-bypassable. The lowering channel chosen here is **not** bypassable and was selected for
     exactly that property.

---

## 5.1) Generated-artifact / driver evidence (end-to-end)

Driver: `A:\wtd\wtd\target\debug\shahin.exe --arena <fixture.sha>`, run via
`A:\wtd\wtd` with `setup_env.ps1` sourced. Fixtures written UTF-8-with-BOM.

| Fixture | Source (Arabic) | exit | `output.exe` | projection dismiss | Verdict |
|---|---|---|---|---|---|
| `proj_move` | `هيكل م { حقل: نص } دالة foo() { متغير ن = م { حقل: "ق" }; متغير ط = ن.حقل; } دالة main() -> عدد { أرجع 0 }` | **1** | **absent** | **2** | REJECTED (no executable) |
| `whole_move` (control) | `دالة main() -> عدد { متغير س = "نص"; متغير ب = س; أرجع 0 }` | **0** | **produced** | 0 | ACCEPTED |
| `enum_unit` (control) | `نوع لون { أحمر, أخضر } دالة foo() { متغير ل = لون::أحمر; } دالة main() -> عدد { أرجع 0 }` | **0** | produced | 0 | ACCEPTED |
| `enum_tuple` (control) | `نوع خيار { ب(عدد) ج(نص) } دالة foo() { متغير خ = خيار::ب(1); } دالة main() -> عدد { أرجع 0 }` | **0** | produced | 0 | ACCEPTED |
| `struct_copy_field` (control) | `هيكل م { حقل: عدد } دالة foo() { متغير ن = م { حقل: 1 }; متغير ط = ن.حقل; } دالة main() -> عدد { أرجع 0 }` | **0** | produced | 0 | ACCEPTED |

Diagnostic emitted for `proj_move` (both during "Arena AST → MIR" and in the fatal MIR-error block):

```
- خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم في نموذج الملكية الحالي (العقدة 8)
```

The driver's own MIR dump for the rejected fixture documents the unsafe materialization that the guard
prevents from ever reaching codegen (Copy, not Move, on both the temp and the destination):

```
Assign(1, struct_construct("م", {"حقل": String("ق")}))
Assign(0, use(copy(1)))
StorageLive(2)
Assign(3, field_access(copy(0), "حقل"))   // ← نسخة (Copy) قراءة الحقل إلى محلي مؤقت
Assign(2, use(copy(3)))                   // temp copied into ط — NOT a Move
Drop(3) ... Drop(2) ... Drop(1) ... Drop(0)
```

Because `generate_mir` returns the rejection and `main.rs` calls `std::process::exit(1)` before codegen,
**no executable is emitted** for the rejected case (verified: `output.exe` absent), while the accepted
cases produce `output.exe`.

---

## 6) Discriminator: avoiding over-rejection (important)

The first guard revision rejected every `FieldAccess`-shaped source with a move fact, which **over-rejected
unit enum-variant construction** (`لون::أحمر`), because the parser represents `Type::Variant` as
`FieldAccess(Identifier("لون"), "أحمر")`. Evidence: `enum_unit` exited 1 with 2 projection diagnostics
before the refinement.

The refined guard mirrors the lowering's own enum/associated-constructor discriminator
(`arena_to_mir.rs:5252`, `lookup_type_id_by_name`): a `FieldAccess` whose immediate object is a
type-named `Identifier` is a constructor, not a projection. After the refinement:

- `enum_unit` and `enum_tuple` → accepted (exit 0, executable produced).
- Copy-typed field reads (`حقل: عدد`) never record a move fact, so they are never rejected
  (`struct_copy_field` → accepted).

Both are now locked by regression tests (§7).

---

## 7) Focused regression coverage

`src/ownership_gate.rs`:
- `golden_drive_ex` (line 3377) — new sibling of `golden_drive` that also returns the lowering
  diagnostics; `golden_drive` now delegates to it (signature unchanged, so all existing callers compile).
- `assert_projection_move_rejected` (line 5547) — asserts the lowering produced a projected-move
  rejection diagnostic (substring `projection move`). Because that substring is emitted **only** by the
  guard, passing implies the guard fired (not some unrelated error).

| Test | Line | Fixture | Assertion |
|------|------|---------|-----------|
| `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (rewritten) | 5567 | move `ن.حقل` then drop root | rejected with guard diagnostic |
| `projection_move_then_use_remaining_field_is_rejected` | 5578 | move `ن.أ` then read `ن.ب` | rejected |
| `projection_move_then_reinit_field_is_rejected` | 5587 | move `ن.حقل`, reinit `ن.حقل`, drop root | rejected |
| `projection_move_nested_is_rejected` | 5596 | `ن.داخلي.حقل` (nested) | rejected |
| `whole_local_move_control_is_accepted` | 5604 | `متغير ب = س;` | no errors; emits `Operand::Move`; records a `MirMoveRecord` |
| `enum_variant_construction_control_is_accepted` | 5632 | `متغير ل = لون::أحمر;` | no errors (over-rejection regression lock) |
| `copy_typed_projection_read_control_is_accepted` | 5646 | copy-typed `ن.حقل` | no errors |

The target test asserts the **compilation verdict** (a lowering error) and the *absence of executable
generation* is established by the driver check in §5.1 — not by runtime non-crash.

---

## 8) Regression results (exact commands and outcomes)

Baseline recorded at AO kickoff (all in `A:/wtd/wtd`, `setup_env.ps1` sourced, `-j 2`):

- lib: **1658 passed / 29 failed / 7 ignored** (failure names == `docs/compiler/SH-OWNSEC-S6-EVIDENCE/lib_failures_s6.txt`)
- ownsec (`sh_ownsec_01_adversarial`): **33 / 3**
- soundness (`sh_soundness_audit`): **3 / 0**

After implementation:

| Command | Result | vs baseline |
|---------|--------|-------------|
| `cargo test --lib --locked -j 2` | **1665 passed / 28 failed / 7 ignored** | +7 passed (6 new + target now passing), −1 failed |
| `cargo test --locked -j 2 --test sh_ownsec_01_adversarial` | **33 / 3** (fails: `ownsec_10`, `ownsec_15`, `ownsec_19`) | identical |
| `cargo test --locked -j 2 --test sh_soundness_audit` | **3 / 0** | identical |
| `cargo test --locked -j 2 --test partial_move` | **15 / 0** | all pass |
| `--test ownership_move` | 3 / 0 | pass |
| `--test ownership_tests` | 8 / 0 | pass |
| `--test ownership_memory_safety` | 28 / 0 | pass |
| `--test ownership_borrow` | 5 / 0 | pass |
| `--test test_golden_ownership` | 11 / 0 | pass |
| `--test test_ownership_regression` | 11 / 0 | pass |
| `--test ownership_gate_e2e_halt` | 0 / 4 | see §8.1 |

**New-failure check:** the post-change lib failure set equals the baseline set minus exactly the target
test. No new failures.

```
baseline 29 after 28
NEW: []
FIXED: ['ownership_gate::tests::dblfree_projection_move_then_root_drop_is_r2_no_exemption']
```

### 8.1) Pre-existing, unrelated failures (disclosed, not caused by this change)

`ownership_gate_e2e_halt` (4 tests) fails on borrow-lifetime/OGA grounds:

```
accept_borrow_continues_into_backend
accept_simple_program_continues_into_backend
unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures
reject_field_borrow_halts_1_before_backend
```

Its fixtures are borrow probes (`&قيمة`, `&ن.حقل`) and the failures are borrow-lifetime diagnostics
(e.g. OGA "قرض" live at function end / OGA-07 exit-code mismatch). The projection-move diagnostic does
**not** appear anywhere in that suite's output (grep of the full log: zero matches), so the guard is inert
for these cases; they are independent of this change. (These tests were not part of the kickoff-recorded
baseline; no baseline run for them exists to diff against. The external AO-07 commits to
`semantic_arena` borrow/operator logic are a plausible cause.)

---

## 9) Projected-move cases that REMAIN UNSUPPORTED (explicit)

Under Option A the following are now **rejected at the transfer host, before executable generation**
whenever the projected place carries a move fact (i.e., its type classifies as owned/managed —
`Move`/`Unresolved`; Copy-typed projections are unaffected):

1. Field move out of a struct then drop of the root — `متغير ط = ن.حقل;` (§ target test).
2. Field move then use of a remaining field — `متغير ط = ن.أ; … متغير س = ن.ب;`.
3. Field move, reinitialize the field, then drop the root — `متغير ط = ن.حقل; ن.حقل = "…";`.
4. Nested projection move — `متغير ط = ن.داخلي.حقل;`.
5. Index-projection moves — `أ[i]` passed to any transfer host (Let/Const/Return/struct-field/assignment).
6. Any projected place at the other transfer hosts (return, const, struct-literal field, assignment RHS):
   all rejected by the same guard.
7. Enum/associated construction (`Type::Variant`) is **explicitly excluded** and remains supported; a
   copy-typed projection read is likewise unaffected.

No projection-aware move/drop elaboration is provided; the guard is the conservative boundary and is the
intended stopping point for this AO.

---

## 10) Boundaries respected

- No projection-aware move/drop elaboration; no new `MirMoveRecord` projection state machine.
- No `ast_to_mir` (legacy pipeline) change.
- No Scope 2 loop fixpoint work; no Scope 1 termination work; no `--force` policy change.
- No unrelated refactor. The only signature change is the local `consuming_transfer` parameter list
  (6 call sites, all already holding `arena`).
- Rejection uses the pre-existing `lower_errors` → `generate_mir` errors channel; **no new enforcement
  path was invented**.
- Working tree preserved; no `--force` semantics altered; semantic diagnostics untouched.

---

## 10) Final line

SCOPE 6 PROJECTION GUARD IMPLEMENTED — EVIDENCE SUBMITTED — AWAITING CLOSURE REVIEW
