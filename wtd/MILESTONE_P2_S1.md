# MILESTONE — P2/S1: المجموعات `متجه` / `خريطة` / `طابور` مع ملكية مُثبتة

**التاريخ:** 2026-12-22 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| اشتقاق Copy/Move للمجموعات من نوع العنصر `T` على المسارين | مُغلق | 28/28 ضابطًا في debug وrelease |
| `متجه<عدد>` و`خريطة<عدد، عدد>` و`طابور<عدد>` و`متجه<متجه<عدد>>` Copy | مُثبَّت | ضوابط Legacy وArena Copy (6) |
| `متجه<نص>` و`خريطة<نص، عدد>` و`طابور<نص>` و`متجه<متجه<نص>>` Move | مُثبَّت | رفض الاستخدام الثاني على المسارين |
| fail-closed لنوع العنصر المجهول | مُغلق | ضابط 11: `متجه<نوع_غير_موجود>` مرفوض في Legacy وArena |
| Drop sites للمجموعات (ودروب الحقل المتبقي) | مُثبَّت | ضوابط 8–10 و16 |
| حساسية الضوابط | 7/7 طفرات كاسرة | Arena Copy/Drop وNumber/Str وLegacy Copy (≥3 قتلى لكل طفرة) |
| السلسلة الكاملة debug | خضراء | 306 أهداف، **4916 ناجحًا، 0 فاشل، 51 متجاهَلًا** |
| ضوابط release | خضراء | `p2_s1_collections_controls` **28/28** · `stdlib_authority_axis` **6/6** · `stdlib_unsupported_boundary` **7/7** |
| السلسلة الكاملة release | 309 أهداف، **4930 ناجحًا، 2 فاشل، 51 متجاهَلًا** (قياس تاريخي) | الفشلان آنذاك في `cli_drop_loss_injection`؛ أُزيل حصر debug في 2026-12-27 فأصبح الاختباران يمرّان في debug وrelease؛ كل ضوابط S1 والمثبِّتات المجاورة خضراء في release |
| التجميد | مُجمَّد محليًا | `%TEMP%\shahin_snap_live10_20261217` + hashes: **571/571** ملف `.rs` (`diff_count=0`) |

## القياس

- **الضوابط:** `tests/p2_s1_collections_controls.rs` — **28/28** في debug وrelease (24 سابقة + 4 ضوابط Copy للأسماء).
- **السلسلة الكاملة debug:** 306 أهداف، 4916 ناجحًا، 0 فاشل، 51 متجاهَلًا.
- **السلسلة الكاملة release:** 309 أهداف، 4930 ناجحًا، 2 فاشل، 51 متجاهَلًا (قياس تاريخي)؛ الفشلان آنذاك في
  `tests/cli_drop_loss_injection.rs` لأن خطّاف الحقن كان محروسًا ببناء debug فقط.
  أُزيل الحصر في 2026-12-27؛ الاختباران يمرّان الآن في debug وrelease، ولا علاقة لهما بـP2/S1.
- **الطفرات:** `tools/mutations/p2-s1-collections-2026-12-19.json` — **killed 7/7, restored 7/7**.
- **الاختبارات المثبِّتة:** `e10_collection_contracts` 9/9، `ao_g2_diag_diff_10_rows` 2/2،
  `m5_diagnostic_surface_baseline` 5/5، `stdlib_authority_axis` 6/6،
  `stdlib_unsupported_boundary` 7/7، `ownership_signature_axis` 9/9 (في debug وrelease).
- **الإصلاح الإنتاجي:** `src/semantic/mod.rs` و`src/semantic_arena.rs` (اشتقاق Copy +
  fail-closed لنوع العنصر المجهول).
- **التجميد:** `%TEMP%\shahin_snap_live10_20261217` + `%TEMP%\snap_live10_hashes.txt` —
  **571/571** ملف `.rs` مطابق للشجرة الحية (`diff_count=0`).

## الحدود

- **العمليات الحقيقية للمجموعات** (`push`/`read`/`enqueue`/`dequeue`) ما زالت ترفضها بوابة
  الملكية؛ ضوابط S1 تستخدم assignment proxies كما نصّ التسجيل المسبق المجمّد. لا ادعاء
  تنفيذ full builtin ops.
- `e16_11` يبقى متجاهَلًا بحدّه المقيس (مسار الإنتاج عبر Legacy `ast_to_mir`).
- P2 تبقى مفتوحة لشرائح S2 (النصوص)، S3 (ملفات/مسارات/بيئة على ويندوز)، S4 (اختبارات
  وحدة + حزم)، وبوابة P2 (10 برامج CLI/نصوص/JSON حقيقية).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push` بلا إذن صريح.

## الملفات

- `docs/compiler/AO-P2-S1-COLLECTIONS-PREREG-01.md` (التسجيل المسبق المجمّد)
- `docs/compiler/RESULTS_P2_S1_COLLECTIONS.md`
- `tools/mutations/p2-s1-collections-2026-12-19.json`
- `tests/p2_s1_collections_controls.rs`
- `src/semantic/mod.rs` و`src/semantic_arena.rs`
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` و`docs/compiler/STATUS.md` (تحديث الحالة)
