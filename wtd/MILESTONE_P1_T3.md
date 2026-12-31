# MILESTONE — P1/T3: مقارنات الأنواع المركبة (`==`)

**التاريخ:** 2026-12-17 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| T3/F-01: `Result ==` ومقارنات الأنواع المركبة | مُغلق | 10/10 ضابطًا في debug وrelease |
| الحالات الجديدة: تداخل `خيار<نتيجة<…>>`، حمل مختلف لنفس الباني، ناتج `Boolean` لـ`إذا` | مثبَّتة بثلاثة ضوابط جديدة | `t3_nested_option_result_same_accepted`, `t3_result_payload_mismatch_rejected`, `t3_comparison_result_is_boolean_in_condition` |
| حساسية الضوابط | 3/3 طفرات كاسرة | accept-all / reject-all-resolved / result-number، واستعادة بايت-مطابقة |

## القياس

- **الضوابط:** `tests/t3_composite_equality_controls.rs` — **10/10** (كانت 7).
- **الطفرات:** `tools/mutations/p1-t3-2026-12-17.json` — **killed 3/3, restored 3/3**.
- **السلسلة (debug):** **300 سطر نتيجة / 4808 أخضر / 0 أحمر / 51 متجاهلًا** (`cargo-exit=0`).
- **release (T3):** **10 أخضر / 0 أحمر / 0 متجاهَل**.
- **الشيفرة الإنتاجية:** لم تتغير في هذه الشريحة؛ فحص التوافق (`semantic_arena.rs:12293`)
  ونوع الناتج `Boolean` (`semantic_arena.rs:9119`) قائمان، والجديد تثبيت الحدود وقتل الطفرات.
- **التجميد:** `%TEMP%\shahin_snap_live6_20261217` + `%TEMP%\snap_live6_hashes.txt`؛
  **559/559** بصمة `.rs` مطابقة للشجرة الحية (`diff_count=0`).

## الحدود

- P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T5)؛ لا ادعاء إغلاق P1.
- `e16_11` يبقى متجاهَلًا بحدّه المقيس (مسار الإنتاج الموحَّد مؤجَّل إلى شريحة هجرة مستقلة).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.

## الملفات

- `docs/compiler/RESULTS_P1_T3_COMPOSITE_EQUALITY.md`
- `tools/mutations/p1-t3-2026-12-17.json`
- `tests/t3_composite_equality_controls.rs` (ثلاثة ضوابط جديدة)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` (تحديث الحالة)
