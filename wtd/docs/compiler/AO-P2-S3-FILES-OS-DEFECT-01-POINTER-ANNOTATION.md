# AO-P2-S3-FILES-OS-DEFECT-01 — pointer annotation rejected on Arena (recorded before fix)

**Date:** 2026-12-23
**Slice:** P2 / S3 — ملفات/مسارات/بيئة.
**Status:** MEASURED DEFECT, recorded before touching production code, as required
by `AO-P2-S3-FILES-OS-PREREG-01.md` §0/§2.
**CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** remains in force.

## 1. Observation (independent probe, both routes)

Probe `%TEMP%\s3_arena_probe.py` (binary: `%TEMP%\shahin_check_target\debug\shahin.exe`)
compiled each program from its own temp working directory with
`SHAHIN_LLVM_PREFIX` / `SHAHIN_W64DEVKIT` set.

Program `typed_arabic_name`:

```shahin
دالة رئيسية() -> عدد {
    متغير خطأ_مجلد: مؤشر = مجلد_أنشئ("د1")
    إذا (مؤشر_إلى_عدد(خطأ_مجلد) == 0) { اطبع_نص("OK") }
    رجع 0
}
```

| Route | Result | Output / diagnostic |
|---|---|---|
| Legacy (default) | compile + run rc=0 | stdout `OK` |
| Arena (`--arena`) | compile rc=1, no executable | `تضارب في الأنواع: 'خطا_مجلد' لا يتطابق مع غير_معروف (السطر 2، العمود 5)` |

The same Arena rejection occurred for other names and initializers:

| Case | Legacy | Arena |
|---|---|---|
| `متغير هـ1: مؤشر = مجلد_أنشئ("د2")` | rc=0 stdout `OK` | compile fail: `'هـ1' لا يتطابق مع غير_معروف` |
| `متغير err: مؤشر = مجلد_أنشئ("د4")` | rc=0 stdout `OK` | compile fail: `'err' لا يتطابق مع غير_معروف` |
| `متغير مسار: نص`, `متغير هـ: مؤشر = مجلد_أنشئ("د5")`, `متغير خ: مؤشر = ملف_اكتب_كامل(مسار, "abc")` | rc=0 stdout `abc` | compile fail: `'هـ'` and `'خ'` do not match `غير_معروف` |
| `متغير خ = مجلد_أنشئ("د3")` (unannotated) | rc=0 stdout `OK` | rc=0 stdout `OK` |
| `متغير خ: مؤشر = مؤشر_جديد(4)` | compile fail (builtin not available on Legacy in this probe shape) | compile fail |

`typed_cwd` (`متغير ح: نص = مسار_التشغيل_الحالي()`) succeeded on both routes;
`ملف_اقرأ_كامل` succeeded on Legacy (`abc`), so the failure is specific to the
`: مؤشر` annotation against a call whose builtin return type is `Pointer`.

## 2. Root cause (read in source, before edit)

- `src/semantic_arena.rs::resolve_pointer_annotation` (~4296–4308) resolves a
  bare `مؤشر` annotation to `ArenaTypeKind::Pointer(Byte)`.
- `src/semantic_arena.rs::builtin_return_type_id` (~1070–1088) maps the
  builtin registry return class `"pointer"` to
  `ArenaTypeKind::Pointer(Unknown)` (e.g. `مجلد_أنشئ`, `ملف_اكتب_كامل`).
- `SemanticArena::types_compatible` (~4013–4096) has arms for Number, Result,
  Optional and Array, but **no `Pointer` arm**, so
  `(Pointer(Byte), Pointer(Unknown))` falls through to `_ => false`.
- `SemanticArena::arena_type_kind_name` (~8449–8492) has no `Pointer` arm and
  renders `Pointer(Unknown)` as `"غير_معروف"`.
- `visit_let_statement` (~9744–9759) reports the mismatch when
  `!types_compatible(annotation_kind, value_kind)`, which is why every typed
  `: مؤشر` binding initialized by an S3 call fails on Arena while Legacy
  (whose type model accepts pointer annotation against pointer/runtime return)
  succeeds.

A separate helper `collect_param_typevar_bindings` already has a `Pointer`
recursion at ~4962–4969, and `check_type_compatible` has the one-way
pointer-from-array arm for B28-E at ~8782–8786; neither repairs the
`types_compatible` path used by `visit_let_statement`.

## 3. Planned fix (frozen before code change)

In `src/semantic_arena.rs`:

1. Add a recursive arm to `types_compatible`:
   `(ArenaTypeKind::Pointer(a), ArenaTypeKind::Pointer(b))` resolves both
   inner TypeIds from `self.types` (default `Unknown`) and returns
   `self.types_compatible(&a_inner, &b_inner)`. `Unknown` is already
   compatible with everything, so `Pointer(Byte)` vs `Pointer(Unknown)` is
   accepted while two resolved different pointer pointees still compare by
   their own rules.
2. Add `ArenaTypeKind::Pointer(_) => "مؤشر".to_string()` to
   `arena_type_kind_name` so diagnostics no longer call a pointer
   `غير_معروف`.

No threshold or test exemption is introduced. Sensitivity check required:
`tests/stdlib_unsupported_boundary.rs`, `stdlib_authority_axis.rs`,
`ownership_signature_axis.rs`, `tests/p2_s1_collections_controls.rs`,
`tests/p2_s2_text_controls.rs` and the new S3 controls. Covered by new S3
control `p2_s3_pointer_annotation_with_file_apis` and mutation
`p2s3-pointer-annotation-compat-reverted`.
