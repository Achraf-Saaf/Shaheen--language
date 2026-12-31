# MILESTONE — P1/T1: monomorphization كامل وأخطاء arity المُشخَّصة (F-03)

**التاريخ:** 2026-12-17 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| أخطاء arity القيمي للدوال العامة (F-03) على المسارين | مُغلق | 15/15 ضابطًا في debug وrelease؛ E20005 بصياغة موحّدة |
| رفض الاستنساخ عند عدم تطابق arity أو تعارض الربط | مُثبَّت | صفر طلبات استنساخ وصفر تخصيصات MIR عند الرفض |
| monomorphization: تمييز الأنواع، الدمج، تطابق الصريح والمستدل | مُثبَّت | 4 ضوابط تخصيص؛ بلا `__unk` ولا ICE |
| إصلاح إنتاجي | منفَّذ | `src/semantic_arena.rs` + `src/semantic/mod.rs` |
| حساسية الضوابط | 5/5 طفرات كاسرة | arity/instantiation guard/conflict/turbofish/legacy |
| بوابة المكتبة ≥80/128 | مُجتازة | **93/128** تشغيليًا (ساكن 94 ناقص `مصفوفة_حرر` المحجوبة E20024) |

## القياس

- **الضوابط:** `tests/p1_t1_generic_arity_controls.rs` — **15/15** (كانت 2).
- **الطفرات:** `tools/mutations/p1-t1-2026-12-17.json` — **killed 5/5, restored 5/5**.
- **السلسلة (debug):** **301 سطر نتيجة / 4838 أخضر / 0 أحمر / 51 متجاهلًا** (`cargo-exit=0`؛ `%TEMP%\full_chain_debug_p1_t1.log`).
- **release (T1):** **15/15**.
- **التجميد:** `%TEMP%\shahin_snap_live9_20261217` + `%TEMP%\snap_live9_hashes.txt`؛
  **560/560** بصمة `.rs` مطابقة للشجرة الحية (`diff_count=0`).

## الحدود

- `e16_11` يبقى متجاهَلًا بحدّه المقيس (توحيد مسار `ast_to_mir` شريحة مستقلة).
- الـ34 تصريحًا غير المدعومة و`مصفوفة_حرر` (E20024) حدود معلنة.
- P1 اكتملت شرائحها الخمس (T1–T5) قياسًا؛ لا `VERIFY_OK` للشجرة الحية، ولا `commit`
  ولا `push` بلا إذن صريح.

## الملفات

- `docs/compiler/RESULTS_P1_T1_MONOMORPHIZATION_ARITY.md`
- `tools/mutations/p1-t1-2026-12-17.json`
- `tests/p1_t1_generic_arity_controls.rs` (15 ضابطًا)
- `src/semantic_arena.rs` و`src/semantic/mod.rs`
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` (تحديث الحالة)
