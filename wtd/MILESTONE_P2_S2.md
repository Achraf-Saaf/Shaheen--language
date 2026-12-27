# MILESTONE — P2/S2: النصوص (UTF-8، تنسيق، glob) مع ربط حرفي مُصلَح

**التاريخ:** 2026-12-23 · **الحالة:** مغلقة قياسًا في debug وrelease، مجمّدة محليًا دون `commit` منّا · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| قصّ النص وحفظ UTF-8 | مُغلق | الضوابط 1، 11 |
| بحث/شرائح بفهرس نقطة ترميز | مُغلق | الضوابط 2، 3 |
| استبدال كل التكرارات وبدايات/نهايات | مُغلق | الضابط 4 |
| تكرار النص وحدود count ≤ 0 | مُغلق | الضوابط 5، 13 |
| تحويل حالة ASCII فقط مع حفظ العربية | مُغلق | الضابط 6 |
| تنسيق `عشري_إلى_نص` (0.1+0.2 → 0.3) | مُغلق | الضوابط 7، 13 |
| تقسيم النصوص والأرقام | مُغلق بحدّ معلن | الضابط 8 |
| glob `*`/`?` واعٍ بنقاط الترميز | مُغلق | الضوابط 9، 10 |
| عدم التراجع الكارثي (قياس تجريبي) | مُثبَّت | الضابط 10 (زمن < 5s) |
| دورة ضغط 200 تكرار على المسارين | مُثبَّت | الضابط 11 |
| مواقع Drop للمحليّات النصية في MIR | مُثبَّت | الضابط 12 |
| تطابق Legacy/Arena | مُثبَّت | كل الضوابط تقارن stdout |
| **ربط النصوص الحرفية عبر `+`** | **عيب مُصلَح** | `AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md` + الضابط 14 + الطفرتان 8/9 |
| حساسية الضوابط | 9/9 طفرات كاسرة | 7 في `runtime.c` + 2 في مساري الربط |
| السلسلة الكاملة debug | خضراء | 311 أهداف، **4951 ناجحًا، 0 فاشل، 51 متجاهَلًا** |
| السلسلة الكاملة release | 309/311 خضراء | 311 أهداف، **4944 ناجحًا، 2 فاشل، 51 متجاهَلًا** (قياس تاريخي)؛ الفشلان آنذاك في `cli_drop_loss_injection`؛ أُزيل حصر debug في 2026-12-27 فأصبحا يمرّان في debug وrelease |
| فحص حواف إضافي (غير مسجَّل كضابط) | لا اختلاف ولا انهيار | ~25 برنامج حواف على المسارين في `RESULTS_P2_S2_TEXT.md` §5.1 |
| التجميد | مُنفَّذ | `%TEMP%\shahin_snap_live11_20261223` + `%TEMP%\snap_live11_hashes.txt` (**572/572** ملف `.rs`، `diff_count=0`) |

## القياس

- **الضوابط:** `tests/p2_s2_text_controls.rs` — **14/14** في debug و**14/14** في release
  (كل ضابط يترجم وينفّذ عبر `shahin` الأصلي و`runtime.c` على Legacy و`--arena`،
  يقارن stdout، يتحقق من exit 0 وغياب `MEMORY LEAK DETECTED`).
- **السلسلة الكاملة debug:** `cargo test --offline --no-fail-fast -j 2` —
  311 سطر `test result:`، **4951 ناجحًا، 0 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_debug_p2_s2.log`، 1899.4s).
- **السلسلة الكاملة release:** `cargo test --offline --release --no-fail-fast -j 4` —
  311 سطر `test result:`، **4944 ناجحًا، 2 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_release_p2_s2.log`، 5605.6s). الفشلان الوحيدان
  `cli_whole_block_drop_loss_is_unavailable_and_reported` و
  `cli_intra_block_drop_loss_is_unavailable_and_reported`
  (`tests/cli_drop_loss_injection.rs:68`)، كانا محروسين ببناء debug فقط
  ويمرّان في debug (`2 passed; 0 failed`)، ولا علاقة لهما بـS2؛ أُزيل الحصر في 2026-12-27
  فأصبحا يمرّان في debug وrelease.
- **الطفرات:** `tools/mutations/p2-s2-text-2026-12-22.json` —
  **killed 9/9, restored 9/9** بايت-مطابق
  (`target/mutation_gate/report-p2-s2-text.json`، 164.4s).
- **الإصلاح الإنتاجي:** `src/mir_to_ir.rs` (تحميل معاملات ربط النصوص حسب شكل
  المعامل لا heuristic اسم `%N`) و`src/ast_to_mir.rs` (نوع ناتج `Add` النصي = `نص`).
- **الاختبارات المثبِّتة (debug وrelease):** `e10_collection_contracts` 9/9،
  `ao_g2_diag_diff_10_rows` 2/2، `m5_diagnostic_surface_baseline` 5/5،
  `stdlib_authority_axis` 6/6، `stdlib_unsupported_boundary` 7/7،
  `ownership_signature_axis` 9/9، `p2_real_programs_e2e` 10/10،
  `p2_s1_collections_controls` 28/28، `p3_net_sync_e2e` 3/3،
  `p3_http_concurrency_fmt_e2e` 3/3.

## الحدود (مقيسة، لا مُخفَّفة)

- كاشف التسريب في `runtime.c` غير مُفعَّل في الملفات المولَّدة (لا
  `shahin_init_memory`)، وبعض دوال S2 تستخدم `malloc/free` مباشرة غير متتبَّع؛
  لا ادعاء توازن كومة شامل، والقياس يثبت مواقع Drop وثبات دورة الضغط وغياب
  رسالة التسريب فقط.
- `مصفوفة_احصل` على مصفوفة نصوص (`نص_تقسيم`) مرفوض بـ`E20004` بحكم حارس
  fail-closed المقصود؛ الضابط 8 يقيس الأطوال والقيم العددية، وفحص إضافي غير
  مسجّل كضابط يثبت أن `مصفوفة_مرجع` تقرأ القطع النصية بأمان على المسارين.
- `shahin_str_merge` يملك معامله الأول (`free(str1)`): `نص_دمج("أ","ب")` يعمل
  على المنصّة المقيسة لكن تمرير نص حرفي/مستعار لعملية مالكة يبقى هشاشة ملكية
  مسجَّلة غير مغلقة.
- عدم التراجع الكارثي مثبَّت على النمط العدائي المسجَّل (`a*a*a*a*a*c`)، لا
  كبرهان صوري شامل.
- لا `VERIFY_OK` للشجرة الحية؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط.
  لم يُنفَّذ `commit` ولا `push` من هذا العمل؛ وكيل متزامن التزم بالملفات أثناء
  العمل وبصمات الشجرة الحية مطابقة لما جرى قياسه.
- S3/S4/P3 لم تُغلق قياسًا ولا تُدَّعى مغلقة.

## التجميد

- اللقطة: `%TEMP%\shahin_snap_live11_20261223` (نسخة كاملة من الشجرة الحية عدا
  `.git`/`target`/أدوات LLVM/`Lang`/`test-tmp`).
- بيان البصمات: `%TEMP%\snap_live11_hashes.txt` (**572/572** ملف `.rs`).
- التحقق: `expected=572 snapshot=572 live=572` مع
  `snapshot_missing=0 snapshot_extra=0 snapshot_mismatch=0 live_missing=0
  live_extra=0 live_mismatch=0` و**`diff_count=0`**.

## الملفات

- `docs/compiler/AO-P2-S2-TEXT-PREREG-01.md` (تسجيل الإغلاق المجمّد)
- `docs/compiler/AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md` (العيب المكتشف قبل الإصلاح)
- `docs/compiler/RESULTS_P2_S2_TEXT.md`
- `tools/mutations/p2-s2-text-2026-12-22.json`
- `tests/p2_s2_text_controls.rs`
- `src/mir_to_ir.rs` و`src/ast_to_mir.rs` (الإصلاح)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` و`docs/compiler/STATUS.md` (تحديث الحالة)
