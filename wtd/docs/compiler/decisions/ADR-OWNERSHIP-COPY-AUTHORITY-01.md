# ADR-OWNERSHIP-COPY-AUTHORITY-01 — Copy vs Move authority for structs

Status: **ACCEPTED — Option C implemented and verified (2026-10-30).**
Date: 2026-10-28 (decision); 2026-10-30 (implementation + closure)
Baseline: `milestone/i9.3` @ `df1efa2`
Related diagnosis: `wtd/docs/compiler/SH-DIAG-ARENA-DEBT-01.md` §4.2–§4.3, §8.1
Related contracts: `wtd/spec/04_ownership.md` §3.8, §4.1; `AO-WITNESS-TCB-CONTRACT-01.md` (T-AI-EXCLUDED)

---

## 1. Decision required

Which rule decides whether a **struct value** is Copy or Move when it is assigned or passed?

This decision gates the `--arena` use-after-move divergence and work items B1–B5. Until it is made, the arena and the default path cannot both be correct, and the fixture/test contract cannot be authoritative.

---

## 2. Evidence

### 2.1 Observed divergence

| Path | `ownership_invalid_use_after_move.wtd` | Records |
|---|---|---|
| default (Path B) | Reject, `E30003` (moved value) | move record present |
| `--arena` (Path A) | **Accept**, executable prints `10` | `move_records=0`, `moves_classified=0`, `uam_checked=0` |

Full evidence: `SH-DIAG-ARENA-DEBT-01.md` §4.2, §4.3.

### 2.2 The spec is not univocal

- **§3.8 (structural):** “Move if any field is move; **Copy if all fields copy**.”
- **§4.1 (opt-in):** “All values are moved by default when assigned or passed as arguments, **unless** the type implements `نسخ_مباشر`.”
- **§4.2:** “Assignment: RHS moved into LHS (unless Copy).”

For `غير_نسخ { قيمة: عدد }`:

- §3.8 implies **Copy** (the only field is `عدد`, a Copy primitive).
- §4.1 implies **Move** (the struct does not implement `نسخ_مباشر`).

### 2.3 Code paths

| Path | Current rule | Location |
|---|---|---|
| Arena | `ArenaTypeKind::Struct`: Copy iff all fields Copy | `src/semantic_arena.rs:1257-1268` |
| Default | `!resolved.is_primitive()` → every non-primitive is Move | `src/semantic/mod.rs:4330-4334` |
| Ownership system | `copy_types` set, primitives pre-registered; `نسخ_مباشر` impls exist | `src/ownership.rs:957-982, 3426-3442`; `src/type_inference/trait_registry.rs:506-508` |
| Builtin trait | `نسخ_مباشر` (default impl) | `src/builtin_registry.rs:53-58` |

The default path does **not** consult `نسخ_مباشر`; it uses primitive-ness as a proxy. The arena does **not** consult `نسخ_مباشر`; it uses structural field Copy-ness.

### 2.4 Fixture and test contract

- Fixture name: `غير_نسخ` = “non-Copy”.
- `tests/test_ownership_regression.rs::use_after_move_is_rejected` expects rejection.
- The fixture does **not** implement `نسخ_مباشر`.

---

## 3. Options

### Option A — §3.8 structural Copy is authoritative

A struct is Copy iff all its fields are Copy; no opt-in marker is required.

| Consequence | Effect |
|---|---|
| Arena | Correct as-is (`move_records=0` for `غير_نسخ`) |
| Default | Must change: stop treating every non-primitive as Move; classify by field Copy-ness |
| Fixture | `غير_نسخ` becomes Copy; the name is misleading |
| Test | `use_after_move_is_rejected` must change or be removed |
| Risk | Every all-Copy struct becomes Copy; assignment copies instead of moves; this changes aliasing semantics and can surprise users. It does not by itself create a double-free (Copy fields have no destructors), but it removes the move/use-after-move signal for such structs. |

### Option B — §4.1 opt-in Copy is authoritative

All values Move by default; a type is Copy only if it implements `نسخ_مباشر`.

| Consequence | Effect |
|---|---|
| Arena | Must change: consult `نسخ_مباشر`/`copy_types`; record a MoveFact for `غير_نسخ` |
| Default | Directionally correct for `غير_نسخ`, but `!is_primitive()` is still a proxy; it must consult `نسخ_مباشر` for non-primitives |
| Fixture | Correct: `غير_نسخ` is Move |
| Test | Correct: rejection is expected |
| Risk | All-Copy structs without the marker become Move-only; ergonomics/performance cost; requires a clear rule for primitives and built-in types |

### Option C — Hybrid: structural eligibility + explicit opt-in (recommended)

A struct is **eligible** for Copy when all fields are Copy (§3.8), but it is **Copy by default only if it implements `نسخ_مباشر`** (§4.1). This is the Rust-like model: structural eligibility plus an explicit marker.

| Consequence | Effect |
|---|---|
| Arena | Change: Copy iff `all fields Copy` **and** `implements نسخ_مباشر`; otherwise MoveFact |
| Default | Change: replace `!is_primitive()` with the same predicate; primitives remain Copy |
| Fixture | Correct: `غير_نسخ` has no marker → Move |
| Test | Correct: rejection is expected |
| Spec | Reconciles §3.8 and §4.1; §3.8 becomes the eligibility rule, §4.1 the default/opt-in rule |
| Risk | Requires a reliable `نسخ_مباشر` query in both paths; a missing/unknown marker must fail closed (Move), not silently Copy |

---

## 4. Recommendation

**Option C.** It is the only option that preserves both normative spec sections without renaming the fixture or weakening the test. It also gives a single predicate both paths can share:

```text
is_copy(T) =
    T is a primitive/builtin Copy type
    OR (T is a struct AND all fields are Copy AND T implements نسخ_مباشر)
```

For `غير_نسخ`, the predicate is false on both paths → Move → the arena must record the MoveFact and reject the use-after-move.

This recommendation is **not** a ruling. The owner must choose A, B, or C.

> **Ruling (2026-10-30): Option C is ACCEPTED and implemented.** The owner
> delegated the decision; Option C was selected because it is the only option
> that preserves both normative sections (§3.8 eligibility + §4.1 opt-in)
> without renaming the fixture or weakening the test.
>
> Implementation:
>
> - `src/semantic_arena.rs`: `copy_marker_types` registry, `is_copy_marker_trait`,
>   `struct_implements_copy_marker`, `pub fn refresh_type_properties`,
>   `pub fn struct_has_copy_marker`; the `Struct` Copy arm requires the marker.
>   Marker impls are recorded even when they have no methods (the arena drops
>   method-less impls from `trait_impls`). A post-analysis refresh covers a
>   marker declared after the type was first interned.
> - `src/semantic/mod.rs`: `is_copy_for_move` / `is_copy_for_move_inner` /
>   `is_copy_field_inner` / `implements_copy_marker`; all three move gates
>   (var init, assignment, call argument) use the predicate. Struct **field**
>   eligibility uses the stricter `is_copy_field_inner`, where `نص` and an
>   owning `مؤشر` are not Copy.
> - Fail-closed: a missing marker or an unknown field type is Move, never Copy.
>
> Verification:
>
> - `semantic_arena::tests::copy_marker_requires_structural_eligibility_and_opt_in`
> - `semantic_arena::tests::copy_marker_declared_after_first_use_still_promotes_to_copy`
> - `tests/test_ownership_regression.rs::{copy_marker_on_all_copy_struct_makes_assignment_copy, all_copy_struct_without_marker_is_move, copy_marker_cannot_override_a_move_field}`
> - CLI: UAM fixture rejected by both paths; positive control accepted by both;
>   structural negative rejected by both.
> - `cargo test --lib` = **1872 passed / 0 failed / 7 ignored**;
>   `cargo test --test test_ownership_regression` = **9 passed / 0 failed / 7 ignored**.
>
> Follow-up (not part of this ruling): enums remain structurally classified;
> a Copy opt-in rule for enums is not yet defined.

---

## 5. Acceptance criteria (for the chosen option)

1. Both paths compute the **same** Copy/Move predicate for every fixture in `tests/fixtures/`.
2. `ownership_invalid_use_after_move.wtd` is rejected by both paths with equivalent diagnostics; the arena gate shows `move_records=1` and `uam_checked=1`.
3. A positive control with an all-Copy struct that **does** implement `نسخ_مباشر` is accepted by both paths and produces no move record.
4. A positive control with an all-Copy struct that does **not** implement `نسخ_مباشر` is Move on both paths (no silent Copy).
5. No change to extern types, the unknown-type rejection policy, or the gate’s no-fabrication ceiling.
6. The ruling is recorded as a spec/contract amendment before code changes.

---

## 6. Out of scope

- Implementing the ruling (B1–B5). **Superseded:** Option C is implemented; B3
  (arena split-borrow dereference lowering) and B5 (arena StorageLive/StorageDead
  balance) are fixed as part of the same continuation.
- The projected-move guard (B2), split-borrow lowering (B3), extra arena drops
  (B4), and MIR storage balance (B5). **B3/B5 fixed; B2/B4 retain their prior
  status.**
- Any AI ownership feature. Per `AO-WITNESS-TCB-CONTRACT-01.md` T-AI-EXCLUDED and the owner ruling of 2026-10-23, AI is excluded from the ownership TCB and comes after the witness/TCB and independent-oracle phases.

---

## 7. References

- `wtd/spec/04_ownership.md` §3.8 (`:101-105`), §4.1 (`:123-131`), §4.2 (`:133-141`).
- `wtd/src/semantic_arena.rs:1257-1268`.
- `wtd/src/semantic/mod.rs:4330-4334`.
- `wtd/src/ownership.rs:957-982, 3426-3442`.
- `wtd/src/type_inference/trait_registry.rs:506-508`.
- `wtd/src/builtin_registry.rs:53-58`.
- `wtd/tests/test_ownership_regression.rs:82, 122, 134`.
- `wtd/docs/compiler/SH-DIAG-ARENA-DEBT-01.md` §4.2–§4.3, §8.1.
- `wtd/docs/compiler/AO-WITNESS-TCB-CONTRACT-01.md` T-AI-EXCLUDED (`:378-380`).
- `wtd/docs/compiler/AO-B1A-NEXT-OBS-CB7-CLOSURE-01.md` §6 (planning order: witness/TCB → oracle → AI guardian).
- `wtd/docs/compiler/decisions/RFC-100_SHAHIN_INTELLIGENCE_PLATFORM.md` §17 (Phase 4 Knowledge Graph → Phase 5 AI API).

---

*End of ADR. Option C accepted, implemented, and verified on 2026-10-30. No Git
mutation was performed.*
