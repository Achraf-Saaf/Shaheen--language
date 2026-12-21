# MILESTONE — P1/T5: استدلال الأنواع المُوسَّع والتشخيصات العربية

**التاريخ:** 2026-12-17 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| T5: استدلال أنواع موسّع + تشخيصات عربية دقيقة | مُغلق | 26/26 ضابطًا في debug وrelease |
| عينة 30 برنامجًا صالحًا بلا خطأ كاذب واتفاق المسارين | مُثبَّتة | `t5_valid_30_program_sample_has_no_false_positives_and_routes_agree` |
| النوع الملموس للدعوة العامة/حقل الهيكل العام/حمولة `نتيجة`/عنصر المصفوفة | مُثبَّت | 7 ضوابط جديدة، منها 3 Arena-only |
| حساسية الضوابط | 4/4 طفرات كاسرة | array / generic call / Result payload / generic struct literal |

## القياس

- **الضوابط:** `tests/p1_t5_type_inference_controls.rs` — **26/26** (كانت 19).
- **الطفرات:** `tools/mutations/p1-t5-2026-12-17.json` — **killed 4/4, restored 4/4**.
- **السلسلة (debug):** **301 سطر نتيجة / 4825 أخضر / 0 أحمر / 51 متجاهلًا** (`cargo-exit=0`).
- **release (T5):** **26/26**.
- **الشيفرة الإنتاجية:** لم تتغير؛ الاستدلال كان قائمًا، والجديد تثبيت النوع الملموس
  وقتل الطفرات، بعد أن كشفت الجولة الأولى أن الضوابط القديمة تقبل دون تثبيت النوع.
- **التجميد:** `%TEMP%\shahin_snap_live8_20261217` + `%TEMP%\snap_live8_hashes.txt`؛
  **560/560** بصمة `.rs` مطابقة للشجرة الحية (`diff_count=0`).

## الحدود

- P1 يبقى مفتوحًا لشريحة **T1** فقط؛ لا ادعاء إغلاق P1.
- `e16_11` يبقى متجاهَلًا بحدّه المقيس.
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.

## الملفات

- `docs/compiler/RESULTS_P1_T5_TYPE_INFERENCE.md`
- `tools/mutations/p1-t5-2026-12-17.json`
- `tests/p1_t5_type_inference_controls.rs` (سبعة ضوابط جديدة)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` (تحديث الحالة)
# MILESTONE — P1: Types and Generics

**Date:** 2026-12-21 · **Status:** Closed by controls · **CAUTION remains**

## Closed slices

- T1: generic monomorphization and arity diagnostics.
- T2: `Option<T>` and `Result<T, E>` copy behavior.
- T3: composite type equality.
- T4: Unicode fold in function names.
- T5: type inference and Arabic diagnostics.

## Evidence

- Targeted P1 controls passed in debug and release on both routes.
- Full suite result recorded on 2026-12-21: 306 targets, 4911 passed, 0 failed, 46 ignored.
- No compiler behavior changed in this closure pass.

## Limits

- `VERIFY_OK` is not claimed for the live tree.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
- P1 closure does not lift the caution and does not close P0/P5.
