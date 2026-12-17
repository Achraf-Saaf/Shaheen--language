# MILESTONE — P1/T4: Unicode fold في أسماء الدوال

**التاريخ:** 2026-12-17 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| T4/F-02: طيّ Unicode في أسماء الدوال | مُغلق | 10/10 ضابطًا في debug وrelease |
| حدود الطيّ (harakat والأرقام العربية-الهندية) | مثبَّتة بضابطين جديدين | `fold_preserves_harakat`, `arabic_indic_digits_fold_to_ascii_inside_identifiers` |
| حساسية الضوابط للطيّ | 3/3 طفرات كاسرة | hamza / taa-marbuta / alef-maqsura، واستعادة بايت-مطابقة |

## القياس

- **الضوابط:** `tests/arabic_fold_roundtrip.rs` — **10/10** (كانت 8).
- **الطفرات:** `tools/mutations/p1-t4-2026-12-17.json` — **killed 3/3, restored 3/3**.
- **السلسلة (debug):** **300 سطر نتيجة / 4805 أخضر / 0 أحمر / 51 متجاهلًا** (`cargo-exit=0`).
- **release (حزمة P1):** **92 أخضر / 0 أحمر / 1 متجاهَل** في 9 أهداف.
- **الشيفرة الإنتاجية:** لم تتغير؛ الطيّ كان قائمًا في `Lexer::normalize_char`، والجديد تثبيت
  حدوده وضوابط قتله.
- **التجميد:** `%TEMP%\shahin_snap_live5_20261217` + `%TEMP%\snap_live5_hashes.txt`؛
  **559/559** بصمة `.rs` مطابقة للشجرة الحية (`diff_count=0`).

## الحدود

- P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T3/T5)؛ لا ادعاء إغلاق P1.
- `e16_11` يبقى متجاهَلًا بحدّه المقيس (مسار الإنتاج الموحَّد مؤجَّل إلى شريحة هجرة مستقلة).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.

## الملفات

- `docs/compiler/RESULTS_P1_T4_UNICODE_FOLD.md`
- `tools/mutations/p1-t4-2026-12-17.json`
- `tests/arabic_fold_roundtrip.rs` (ضابطان جديدان)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` (تحديث الحالة)
