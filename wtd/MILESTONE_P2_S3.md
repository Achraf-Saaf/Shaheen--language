# MILESTONE — P2/S3: الملفات والمسارات والبيئة على ويندوز أولًا

**التاريخ:** 2026-12-23 · **الحالة:** مغلقة قياسًا في debug وrelease، مجمّدة محليًا دون `commit` منّا · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| مسارات UTF-8 صارمة على ويندوز | مُغلق | الضوابط 1، 5، 13 |
| إنشاء مجلدات متداخلة ووجود ملف/مجلد | مُغلق | الضوابط 1، 5، 6 |
| كتابة/قراءة كاملة وقراءة سطور مع EOF وسطر فارغ | مُغلق | الضوابط 1، 4، 5، 13 |
| مقابض ملفات generation-checked وأوضاع 0/1/2/3 | مُغلق | الضابط 4 |
| إغلاق مزدوج/رمز غير صالح يعيد −1 | مُغلق | الضابط 4 |
| طبقة `_..._c` (فتح/إغلاق/قراءة/كتابة/وجود/حذف/مسار) | مُغلق | الضابط 5 |
| عقود NULL للنجاح ونص خطأ heap للفشل | مُغلق | الضابطان 2، 6 |
| حجم الملف بالبايتات مقابل طول النص بنقاط الترميز | مُغلق | الضابط 7 |
| متغيرات البيئة UTF-8 (get/set/remove) | مُغلق | الضابط 8 |
| وسائط CLI UTF-8 (`argc`/`argv`) | مُغلق | الضابط 9 |
| `نظام_اسم` = Windows ومسارات العمل الثلاثة | مُغلق | الضابط 10 |
| ملف كبير >64KB (160,000 بايت) | مُغلق | الضابط 11 |
| مواقع Drop في MIR وعدم إسقاط المؤقت المجهول | مُثبَّت | الضابط 12 + الطفرة 9 |
| تطابق Legacy/Arena في stdout | مُثبَّت | كل الضوابط تقارن stdout |
| **رفض `: مؤشر` مع دوال S3 على Arena** | **عيب مُصلَح** | `AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION.md` + الضابط 2 + الطفرة 8 |
| **إسقاط مزدوج لمؤقت دمج النصوص على Arena** | **عيب مُصلَح** | `AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.md` + الضابطان 3، 12 + الطفرة 9 |
| حساسية الضوابط | 9/9 طفرات كاسرة | 7 في `runtime.c` + 1 في `semantic_arena.rs` + 1 في `arena_to_mir.rs` |
| السلسلة الكاملة debug | خضراء | 312 أهداف، **4965 ناجحًا، 0 فاشل، 51 متجاهَلًا** |
| السلسلة الكاملة release | 312/314 خضراء | 314 أهداف، **4960 ناجحًا، 2 فاشل، 51 متجاهَلًا** (قياس تاريخي)؛ الفشلان آنذاك في `cli_drop_loss_injection`؛ أُزيل حصر debug في 2026-12-27 فأصبحا يمرّان في debug وrelease |
| التجميد | مُنفَّذ | `%TEMP%\shahin_snap_live12_20261223` + `%TEMP%\snap_live12_hashes.txt` (**573/573** ملف `.rs`، `diff_count=0`) |

## القياس

- **الضوابط:** `tests/p2_s3_files_os_controls.rs` — **14/14** في debug و**14/14** في
  release (كل ضابط يترجم وينفّذ عبر `shahin` و`runtime.c` على Legacy و`--arena`،
  يقارن stdout، ويتحقق من exit 0 وغياب `MEMORY LEAK DETECTED`).
- **السلسلة الكاملة debug:** `cargo test --offline -j 2` — 312 سطر `test result:`،
  **4965 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s3.log`).
- **السلسلة الكاملة release:** `cargo test --release --offline --no-fail-fast -j 2` —
  314 سطر `test result:`، **4960 ناجحًا، 2 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_release_p2_s3.log`). الفشلان الوحيدان
  `cli_whole_block_drop_loss_is_unavailable_and_reported` و
  `cli_intra_block_drop_loss_is_unavailable_and_reported`
  (`tests/cli_drop_loss_injection.rs:68`)، كانا محروسين ببناء debug فقط
  ويمرّان في debug (`2 passed; 0 failed`)، ولا علاقة لهما بـS3؛ أُزيل الحصر في 2026-12-27
  فأصبحا يمرّان في debug وrelease؛ يشمل
  `p2_s3_files_os_controls` 14/14.
- **الطفرات:** `tools/mutations/p2-s3-files-os-2026-12-23.json` — **killed 9/9،
  restored 9/9** بايت-مطابق (`target/mutation_gate/report-p2-s3-files-os.json`).
- **الإصلاحات الإنتاجية:** `src/semantic_arena.rs` (توافق `Pointer`+`Pointer` واسم
  `مؤشر` في التشخيص) و`src/arena_to_mir.rs` (`consumed_owned_temps` واستبعاد
  المؤقت المجهول من إسقاط النطاق/الخروج مع إبقاء `StorageDead`).
- **الاختبارات المثبِّتة المجاورة (debug وrelease):** `e10_collection_contracts` 9/9،
  `ao_g2_diag_diff_10_rows` 2/2، `m5_diagnostic_surface_baseline` 5/5،
  `stdlib_authority_axis` 6/6، `stdlib_unsupported_boundary` 7/7،
  `ownership_signature_axis` 9/9، `p2_s1_collections_controls` 28/28،
  `p2_s2_text_controls` 14/14.

## الحدود (مقيسة، لا مُخفَّفة)

- كاشف التسريب في `runtime.c` غير مُفعَّل في الملفات المولَّدة، وبعض مساعدات S3
  تستخدم `malloc/free` مباشرة؛ لا ادعاء توازن كومة شامل.
- قراءة السطور/الملف نصّية UTF-8 بلا NUL مضمَّن؛ `shahin_file_read_line_result` غير
  مربوطة بالـABI اللغوي.
- شواذّ تسجيل `_فتح_ملف_c` (`number`) و`_احصل_مسار_حالي_c` (`string`) موثقة كما قيست.
- `متغير خطأ = ...` (الاسم بالضبط) يُخفَّض كبنى نتيجة 0 بدل القيمة؛ لم يُعدَّل في S3
  وسُمِّيت متغيرات الضوابط بأسماء أخرى.
- `مؤشر_جديد` مع `: مؤشر` يفشل على المسارين معًا بلا تشخيص مطبوع؛ لم يُغلق في S3.
- الإغلاق توثيق/قياس لتنفيذ S3 الموجود مسبقًا في الشجرة، مع تسجيل مسبق مجمّد للعقد
  والضوابط والطفرات والعيبين قبل أي تعديل إنتاجي من هذا العمل.
- لا `VERIFY_OK` للشجرة الحية؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط.
  لم يُنفَّذ `commit` ولا `push`. S4/P3 لم تُغلق قياسًا ولا تُدَّعى مغلقة.

## التجميد

- اللقطة: `%TEMP%\shahin_snap_live12_20261223` (نسخة كاملة من الشجرة الحية عدا
  `.git`/`target`/أدوات LLVM/`Lang`/`test-tmp`).
- بيان البصمات: `%TEMP%\snap_live12_hashes.txt`.
- التحقق: `expected=573 snapshot=573 live=573` مع
  `snapshot_missing=0 snapshot_extra=0 snapshot_mismatch=0 live_missing=0
  live_extra=0 live_mismatch=0` و**`diff_count=0`**.
- ملاحظة provenance: وكيل متزامن (Codebuff) التزم ملفات S3 في commit
  `1a0b014f` قبل اكتمال قياس release؛ لم ينفّذ هذا العمل `commit`/`push`،
  والتوثيق النهائي في الشجرة الحية.

## الملفات

- `docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md` (التسجيل المسبق المجمّد)
- `docs/compiler/AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION.md`
- `docs/compiler/AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.md`
- `docs/compiler/RESULTS_P2_S3_FILES_OS.md`
- `tools/mutations/p2-s3-files-os-2026-12-23.json`
- `tests/p2_s3_files_os_controls.rs`
- `src/semantic_arena.rs` و`src/arena_to_mir.rs` (الإصلاح)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` و`docs/compiler/STATUS.md` (تحديث الحالة)
