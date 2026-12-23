# AO-P2-S3-FILES-OS-DEFECT-02 — Arena double-drops text concatenation temp bound to local (recorded before fix)

**Date:** 2026-12-23
**Slice:** P2 / S3 — ملفات/مسارات/بيئة.
**Status:** MEASURED DEFECT, recorded before touching production code, as required
by `AO-P2-S3-FILES-OS-PREREG-01.md` §0/§2.
**CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** remains in force.

## 1. Observation (independent probe, both routes)

Probe `%TEMP%\s3_heap_probe.py` (binary: `%TEMP%\shahin_check_target\debug\shahin.exe`)
compiled and ran each program in its own temp directory. Measured outputs:

| Case | Program shape | Legacy | Arena |
|---|---|---|---|
| `only_literals` | two `نص = "مرحبا"` locals printed | rc=0 `مرحبا\nمرحبا` | rc=0 same |
| `concat_var_used` | `متغير ب: نص = "مرح" + "با"; اطبع_نص(ب)` | rc=0 `مرحبا` | stdout `مرحبا` then **rc=3221226356 (0xC0000374 heap corruption)** |
| `concat_var_unused` | `متغير ب: نص = "مرح" + "با"` unused | rc=0, empty | **rc=3221226356** |
| `concat_two_inputs` | `متغير أ: نص = "مرحبا"; متغير ب…; اطبع_نص(أ)` | rc=0 `مرحبا` | `مرحبا` then **rc=3221226356** |
| `concat_two_unused` | both unused | rc=0 | **rc=3221226356** |
| `concat_cmp_unused` | both plus `مقارنة_نصوص(أ, ب)` printed `0` | rc=0 `0` | `0` then **rc=3221226356** |
| `var_plus_var` | `متغير أ: نص="مرح"; متغير ب: نص="با"; متغير ج: نص = أ + ب; اطبع_نص(ج)` | rc=0 `مرحبا` | `مرحبا` then **rc=3221226356** |
| `call_into_print` | `اطبع_نص("مرح" + "با")` (no binding) | rc=0 `مرحبا` | rc=0 `مرحبا` |
| `concat_local_scope` | concat inside `إذا (1 == 1) { … }` in this rebuild | rc=0 `مرحبا` | rc=0 `مرحبا` |

The earlier observed shape (`concat_local_scope` failing) is retained as a
historical probe note; the fixed control for this defect uses the direct
binding shapes above, which reproduce deterministically in the current build.
`%TEMP%\s3_arena_probe.py` also measured `string_eq` (concat binding +
comparisons) as Legacy rc=0 vs Arena rc=3221226356 after printing `EQ_FALSE`
and `CMP_EQ`.

## 2. MIR evidence (measured via `%TEMP%\s3_dump_probe.py`)

Program:

```shahin
دالة رئيسية() -> عدد {
    متغير ب: نص = "مرح" + "با"
    اطبع_نص(ب)
    رجع 0
}
```

Legacy MIR (`%TEMP%\s3_dump_probe\mir_legacy.txt`), block 0:
`Assign Local1 = BinaryOp(Add, "مرح", "با")`,
`Assign Local0 = Use(Copy(TypeId(7), Local1))`;
block 1: only `Drop(Local0, 0)` then `StorageDead(0)`, `StorageDead(1)`.
`Local1` (anonymous temp, `name: None`) is **not** dropped.

Arena MIR (`%TEMP%\s3_dump_probe\mir_arena.txt`), same block 0 instructions,
but block 1 has:

```text
Drop(Local { local: 1, projection: [] }, 0)
Drop(Local { local: 0, projection: [] }, 1)
StorageDead(0)
```

Both the anonymous temp `Local1` and the named binding `Local0` own the same
concatenated buffer and both are destroyed on `رجع 0`, causing the
`0xC0000374` heap-corruption exit.

## 3. Root cause (read in source, before edit)

- In Arena `src/arena_to_mir.rs::LetStatement` (~5584–5798), `first_temp_local`
  is captured before lowering the initializer (~5702), the concat result is an
  anonymous owned temp `Local1`, and `Assign Local0 = Use(Copy(Local1))` is
  emitted (~5795). `consuming_transfer` (~1701) only flips `Copy` to `Move`
  when a semantic move fact exists at that node; an `InfixExpression` concat
  has no such fact, so the binding stays a shallow `Copy`.
- Arena has no equivalent of Legacy's `consume_anonymous_owned_temp`
  (`src/ast_to_mir.rs` ~3573–3606, called from `LetStatement` ~4448), which
  inserts the anonymous temp into `moved_locals` / `definitely_moved_locals`
  when it is an empty-projection `Copy` of an unnamed owning temp created
  after `first_temp_local`; Legacy scope/tail/try drop sweeps check
  `moved_locals` (~3192, ~3324, ~3426, ~5827) and skip that temp.
- In Arena, `drop_scope_locals` (~1073–1161) and `drop_all_active_locals`
  (~1251–1573) drop every local whose `type_properties_of(ty).is_drop` is
  true, with no exclusion for such a consumed anonymous temp. At function exit
  block 1 both `Local1` and `Local0` are dropped.

## 4. Planned fix (frozen before code change)

Mirror the Legacy ownership transfer in `src/arena_to_mir.rs`:

1. Add `consumed_owned_temps: std::collections::HashSet<LocalId>` to
   `ArenaToMir` (init in `new`), cleared at each function body start alongside
   `scoped_drop_locals` (~4906/~5070), and save/clear/restore around closure
   MIR lowering because closure local IDs restart at 0.
2. Add `consume_anonymous_owned_temp(&mut self, operand: &Operand,
   dest_local: LocalId, first_temp_local: LocalId, mir: &MirFunction)`
   with the same checks as Legacy: `Operand::Copy`, empty projection,
   `src_local >= first_temp_local`, both local IDs in range,
   `mir.locals[src_local].name.is_none()`, and source local type
   `self.semantic().type_properties_of(ty).is_drop`; insert `src_local` into
   `consumed_owned_temps`.
3. Call it in `LetStatement` after the consuming/indexed transfer resolution
   and before emitting `Assign` (~5792), so only the binding keeps the drop.
4. Exclude `consumed_owned_temps` from `Drop` emission in
   `drop_scope_locals` and `drop_all_active_locals` while keeping the existing
   `StorageDead` emission (`is_excluded` / condition, not skipping the
   StorageDead branch).

No threshold or test exemption is introduced. Sensitivity checks: S1/S2
controls, `tests/ao_g2_diag_diff_10_rows.rs`,
`tests/m5_diagnostic_surface_baseline.rs`,
`tests/stdlib_unsupported_boundary.rs`, `e10_collection_contracts.rs` and the
new S3 controls. Covered by new S3 controls
`p2_s3_concat_bound_text_local_survives_scope_sweep` and
`p2_s3_arena_temp_ownership_mir_drop_evidence`, plus mutation
`p2s3-temp-drop-exclusion-reverted`.
