# RESULTS — P2/S3: الملفات والمسارات والبيئة على ويندوز أولًا

**التاريخ:** 2026-12-23 · **الشريحة:** P2 / S3 (`ملفات.sha` + `نظام_تشغيل.sha`) · **الحالة:** مغلقة قياسًا في debug وrelease، مجمّدة محليًا، بلا `commit`/`push` منّا
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 0. ملاحظة المصدر (مقيسة، لا مُخفاة)

تنفيذ S3 الأساسي (دوال `runtime.c` وخريطة الربط) كان موجودًا في الشجرة الحية قبل بدء
إغلاق هذه الشريحة (من عمل متزامن؛ انظر `docs/compiler/STATUS.md` §S3). لذلك لا يدّعي
هذا الإغلاق تسجيلًا مسبقًا قبل كتابة التنفيذ نفسه؛ ما جُمِّد قبل أي تعديل إنتاجي هو:
عقد القياس، الضوابط المخصّصة، العيبان المقيسان، وخطة الطفرات
(`docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md`). العيبان سُجِّلا في وثيقتين مستقلتين
**قبل** لمس `src/semantic_arena.rs` و`src/arena_to_mir.rs`.

## 1. العقد المقيس

المصدر: `src/qamar/runtime.c` (1704–1784، 1797–1900، 2056–2098، 2145–2263،
2265–2388، 3792–3909)، `src/builtin_registry.rs`، `src/ast_to_mir.rs`
(`builtin_runtime_name_exact`)، `src/arena_to_mir.rs` (8546/8558)،
`src/stdlib/ملفات.sha` و`src/stdlib/نظام_تشغيل.sha`.

- **المسارات UTF-8 صارمة:** التحويل إلى UTF-16 بـ`MultiByteToWideChar(CP_UTF8,
  MB_ERR_INVALID_CHARS)`، ودوال Win32/CRT العريضة، بلا رجوع إلى صفحة الترميز النشطة.
  مسار NULL/فارغ أو UTF-8 غير صالح يفشل (NULL / 0 / −1 حسب الدالة).
- **`مجلد_أنشئ`:** ينشئ كل المكوّنات الناقصة لمسار متداخل (فاصل `/` أو `\`)، والمجلد
  الموجود نجاح؛ NULL نجاح أو نص خطأ heap.
- **`ملف_اكتب_كامل`:** يكتب `strlen` بايتًا؛ NULL نجاح أو نص خطأ heap. **`ملف_احذف`:**
  NULL نجاح أو نص خطأ heap.
- **`ملف_موجود` / `_يوجد_ملف_c`:** 1 للملف العادي فقط، 0 للمفقود/المجلد/NULL.
  **`مجلد_موجود` / `_يوجد_مجلد_c`:** 1 للمجلد الموجود، 0 وإلا.
  `_احذف_ملف_c` و`_أنشئ_مجلد_c` يعيدان 0 نجاح و−1 فشل.
- **`ملف_الحجم`:** حجم الملف **بالبايتات** أو −1 للمفقود/NULL. منفصل عن `طول_نص`
  الذي يعدّ نقاط ترميز Unicode (قياس الضابط 7: `مرحبا` = 10 بايت مقابل 5 نقاط؛
  `abc` = 3/3).
- **`ملف_اقرأ_كامل`:** نص heap حتى 1 MiB (`MAX_STRING_LENGTH`) أو NULL للمفقود/NULL.
  الضوابط تستخدم محتوى نصيًا بلا NUL مضمَّن.
- **`ملف_افتح(مسار, وضع)`:** الأوضاع `0=rb`، `1=wb`، `2=ab`، `3=r+b`؛ أي وضع آخر
  يعيد 0. الرموز المميزة generation-checked (`index_bits=17`، 4096 خانة كحد أقصى،
  0 غير صالح) أو 0 عند الفشل. `_فتح_ملف_c(مسار, نص_الوضع)` يعيد النوع نفسه.
- **`ملف_أغلق` / `_إغلاق_ملف_c` / `_اغلاق_ملف_c`:** 0 نجاح، −1 لرمز غير صالح أو
  مغلق مسبقًا أو فشل `fclose`. إغلاق رمز مغلق مرتين يعيد −1 (حارس generation).
- **`ملف_اكتب` / `_اكتب_c` / `ملف_اقرأ_سطر` / `_اقرأ_سطر_c` / `_اقرا_سطر_c`:**
  كتابة `strlen` أو `طول` بايتًا؛ قراءة سطر نص heap مع إزالة `\n` و`\r` نهائي،
  السطر الفارغ `""` ليس NULL، وNULL عند EOF/الخطأ/رمز مغلق، وسقف 1 MiB.
- **المسار الحالي والبيئة:** `مسار_التشغيل_الحالي` / `نظام_مسار_العمل` /
  `_احصل_مسار_حالي_c` مسار مطلق UTF-8 على heap أو NULL؛ `نظام_اسم` = `"Windows"`؛
  `نظام_عدد_وسائط`/`نظام_وسيط` عبر `CommandLineToArgvW` مع `""` لفهرس سالب/خارج
  المدى؛ `نظام_متغير_البيئة` يعيد `""` لمفتاح فارغ/متغير مفقود/قيمة فارغة؛
  `نظام_عيّن_متغير` و`نظام_احذف_متغير` يعيدان 0 نجاح و−1 لمفتاح فارغ/فشل.
- **شواذّ التسجيل المقيسة (توثيق لا تخفيف):** `_فتح_ملف_c` مُصنَّف `number` في
  `builtin_registry.rs` مع إعلانه `-> مؤشر`؛ `_احصل_مسار_حالي_c` مُصنَّف `string`
  مع عودة runtime بمقبض `char*`؛ `_اقرأ_سطر_c`/`_اقرا_سطر_c` مربوطان بـ
  `shahin_file_read_line` النصي لا `shahin_file_read_line_result`؛
  `ملف_حرر_نتيجة_نص` غير مربوط في `builtin_runtime_name_exact`، لذا ضوابط الخطأ
  تحرّر نص الخطأ العائد عبر `تحرير` (المربوط بـ`shahin_free`).

## 2. العيبان المكتشفان والمُصلَحان

سُجِّل كل عيب في وثيقة مستقلة **قبل** تعديل الكود الإنتاجي:

### 2.1 `AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION`

- **القياس قبل الإصلاح:** `متغير خطأ_مجلد: مؤشر = مجلد_أنشئ("د1")` ينجح على Legacy
  (`rc=0`، stdout `OK`)، ويفشل على Arena في الترجمة (`rc=1`) بـ:
  `تضارب في الأنواع: 'خطا_مجلد' لا يتطابق مع غير_معروف (السطر 2، العمود 5)`.
  تكرر الرفض مع `هـ1` و`err` و`هـ` و`خ`؛ الربط غير المصرَّح (`متغير خ = مجلد_أنشئ(...)`)
  نجح على المسارين.
- **السبب:** `resolve_pointer_annotation` يعيد `Pointer(Byte)`، و`builtin_return_type_id`
  يعيد `Pointer(Unknown)`، و`types_compatible` لم يكن فيه فرع `Pointer`، و
  `arena_type_kind_name` لم يكن فيه فرع `Pointer` فكان يطبع `غير_معروف`.
- **الإصلاح:** فرع `Pointer` متكرر في `types_compatible` (`src/semantic_arena.rs`،
  توافق recursive للداخل حيث `Unknown` متوافق مع الكل) وفرع `Pointer(_) => "مؤشر"`
  في `arena_type_kind_name`.
- **الحارس:** الضابط 2 والطفرة `p2s3-pointer-annotation-compat-reverted`.

### 2.2 `AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP`

- **القياس قبل الإصلاح:** `متغير ب: نص = "مرح" + "با"; اطبع_نص(ب)` يطبع `مرحبا` ثم
  يخرج `3221226356` / `0xC0000374` (فساد كومة) على Arena، بينما Legacy `rc=0`.
  تكرر الانهيار مع `concat_var_unused` و`concat_two_inputs` و`concat_two_unused` و
  `concat_cmp_unused` و`var_plus_var` و`string_eq`؛ `only_literals` و`call_into_print`
  و`concat_local_scope` سليمة. MIR المقيس أظهر في Legacy:
  `Assign Local1 = BinaryOp(Add, "مرح", "با")` ثم `Assign Local0 = Use(Copy(Local1))`،
  وعند `رجع 0` يُسقَط `Local0` فقط؛ أما Arena فأسقطت `Local1` (المؤقت المجهول) و
  `Local0` معًا (ملكيتان لنفس المخزن).
- **السبب:** `ArenaToMir::LetStatement` لم يكن ينقل ملكية المؤقت المجهول المنسوخ إلى
  الربط كما يفعل Legacy في `consume_anonymous_owned_temp`، فبقيت كل من
  `drop_scope_locals` و`drop_all_active_locals` تسقط المؤقت والربط معًا.
- **الإصلاح:** في `src/arena_to_mir.rs`: حقل `consumed_owned_temps: HashSet<LocalId>`
  يُصفَّر مع `scoped_drop_locals` في بداية كل دالة (4921/5083) ويُحفظ/يُستعاد حول خفض
  closures (10224/10364، لأن معرّفات المحليات تبدأ من 0 داخل closure)؛ دالة
  `consume_anonymous_owned_temp` تطابق شروط Legacy (`Operand::Copy`، إسقاط فارغ،
  `src_local >= first_temp_local`، الفهارس ضمن `locals`، `name.is_none()`، ونوع
  المصدر `is_drop`) وتُستدعى في `LetStatement` بعد `consuming_transfer` وقبل
  `Assign`؛ واستبعاد المؤقت من إسقاط `drop_scope_locals` و`drop_all_active_locals`
  مع إبقاء `StorageDead`.
- **الحارس:** الضابطان 3 و12 والطفرة `p2s3-temp-drop-exclusion-reverted`.

## 3. الضوابط (14/14)

الملف: `tests/p2_s3_files_os_controls.rs` — كل ضابط يترجم وينفّذ برنامجًا حقيقيًا
عبر `CARGO_BIN_EXE_shahin` و`src/qamar/runtime.c` على المسارين (Legacy وArena
`--arena`)، ويقارن stdout حرفيًا ويتحقق من exit 0 وغياب `MEMORY LEAK DETECTED`،
مع مجلد عمل مؤقت فريد لكل حالة.

| # | الضابط | ما يغطيه |
|---|---|---|
| 1 | `p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes` | مجلد عربي متداخل + وجود مجلد/ملف + كتابة/قراءة كامل + حجم بايتات + قراءة سطور مع سطر فارغ وEOF + حذف + مفقود NULL |
| 2 | `p2_s3_pointer_annotation_with_file_apis` | `: مؤشر` مع `مجلد_أنشئ` و`ملف_اكتب_كامل` و`ملف_احذف` (حارس العيب 01) + تحرير نص الخطأ |
| 3 | `p2_s3_concat_bound_text_local_survives_scope_sweep` | دمج نصي إلى محلي مستخدم/غير مستخدم + مدخلين + متغير+متغير + نطاق كتلة + طباعة مباشرة (حارس العيب 02) |
| 4 | `p2_s3_file_handles_lifecycle_modes_and_token_semantics` | الأوضاع 0/1/2/3 + وضع غير صالح + إغلاق مزدوج −1 + رمز 0 −1 + فتح مفقود + EOF |
| 5 | `p2_s3_c_layer_file_and_dir_helpers` | `_فتح_ملف_c`/`_إغلاق_ملف_c`/`_اغلاق_ملف_c`/`_اقرأ_سطر_c`/`_اقرأ_كامل_c`/`_اكتب_c`/`_اكتب_كامل_c`/`_يوجد_ملف_c`/`_يوجد_مجلد_c`/`_أنشئ_مجلد_c`/`_احذف_ملف_c`/`_احصل_مسار_حالي_c` |
| 6 | `p2_s3_error_sentinel_contracts` | NULL للنجاح ونص خطأ heap للفشل في قراءة/كتابة/حذف/إنشاء مجلد، مع تحرير الرسالة عبر `تحرير` |
| 7 | `p2_s3_file_size_bytes_vs_text_length_codepoints` | `ملف_الحجم` بايتات مقابل `طول_نص` نقاط ترميز (عربي 10/5، ASCII 3/3) |
| 8 | `p2_s3_env_utf8_get_set_remove` | متغير بيئة بقيمة عربية + مفقود `""` + حذف ثم `""` + مفتاح فارغ −1 |
| 9 | `p2_s3_args_utf8_argv_and_argc` | وسائط CLI عربية ومسافات + `نظام_عدد_وسائط` + فهرس سالب/خارج المدى `""` |
| 10 | `p2_s3_cwd_and_os_name_windows` | `نظام_اسم`=`Windows` + مسار العمل مطلق وغير فارغ ومتطابق بين الدوال الثلاث |
| 11 | `p2_s3_large_file_over_64kb_roundtrip` | ملف UTF-8 بحجم 160,000 بايت (80,000 نقطة ترميز) كتابة/حجم/قراءة/مقارنة/حذف |
| 12 | `p2_s3_arena_temp_ownership_mir_drop_evidence` | `check_with_drop_sites`: موقع Drop واحد لكل محلي نصي مسمّى ولا Drop للمؤقت المجهول (حارس العيب 02 في MIR) |
| 13 | `p2_s3_routes_parity_combined_files_pipeline` | خط أنابيب S3 مركّب: مجلد/ملف/سطور/مسار/OS/بيئة/دمج نصي/حذف |
| 14 | `p2_s3_file_ops_cycle_stress` | 25 دورة كتابة/قراءة/حذف مع ثبات stdout وexit 0 |

### القياس

- debug: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s3_controls_debug2.log` / ضمن
  `%TEMP%\p2_s3_sensitive_debug.log`).
- release: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s3_sensitive_release.log`).

### الاختبارات المثبِّتة المجاورة (debug وrelease)

| الهدف | debug | release |
|---|---|---|
| `p2_s3_files_os_controls` | 14 passed; 0 failed | 14 passed; 0 failed |
| `p2_s2_text_controls` | 14 passed; 0 failed | 14 passed; 0 failed |
| `p2_s1_collections_controls` | 28 passed; 0 failed | 28 passed; 0 failed |
| `e10_collection_contracts` | 9 passed; 0 failed | 9 passed; 0 failed |
| `ao_g2_diag_diff_10_rows` | 2 passed; 0 failed | 2 passed; 0 failed |
| `m5_diagnostic_surface_baseline` | 5 passed; 0 failed | 5 passed; 0 failed |
| `stdlib_authority_axis` | 6 passed; 0 failed | 6 passed; 0 failed |
| `stdlib_unsupported_boundary` | 7 passed; 0 failed | 7 passed; 0 failed |
| `ownership_signature_axis` | 9 passed; 0 failed | 9 passed; 0 failed |

## 4. بوّابة الطفرات (killed 9/9، restored 9/9)

الكتالوج: `tools/mutations/p2-s3-files-os-2026-12-23.json` · التقرير:
`target/mutation_gate/report-p2-s3-files-os.json`.

| الطفرة | الملف | الفشل | القاتلون المطابقون | الاستعادة |
|---|---|---|---|---|
| `p2s3-file-open-mode-one-read` | `src/qamar/runtime.c` | 1 | `p2_s3_file_handles_lifecycle_modes_and_token_semantics` | بايت-مطابق |
| `p2s3-file-open-append-truncates` | `src/qamar/runtime.c` | 1 | `p2_s3_file_handles_lifecycle_modes_and_token_semantics` | بايت-مطابق |
| `p2s3-read-line-keeps-newline` | `src/qamar/runtime.c` | 3 | `p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes` | بايت-مطابق |
| `p2s3-dir-create-shallow` | `src/qamar/runtime.c` | 4 | `p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes` | بايت-مطابق |
| `p2s3-file-size-wrong-count` | `src/qamar/runtime.c` | 4 | `p2_s3_roundtrip_utf8_arabic_dirs_files_both_routes`، `p2_s3_file_size_bytes_vs_text_length_codepoints` | بايت-مطابق |
| `p2s3-argv-off-by-one` | `src/qamar/runtime.c` | 1 | `p2_s3_args_utf8_argv_and_argc` | بايت-مطابق |
| `p2s3-env-get-missing-nonempty` | `src/qamar/runtime.c` | 1 | `p2_s3_env_utf8_get_set_remove` | بايت-مطابق |
| `p2s3-pointer-annotation-compat-reverted` | `src/semantic_arena.rs` | 1 | `p2_s3_pointer_annotation_with_file_apis` | بايت-مطابق |
| `p2s3-temp-drop-exclusion-reverted` | `src/arena_to_mir.rs` | 3 | `p2_s3_concat_bound_text_local_survives_scope_sweep`، `p2_s3_arena_temp_ownership_mir_drop_evidence` | بايت-مطابق |

كل طفرة تكسر ضابطًا مسجلًا وتُستعاد بصمة الملف بايتًا ببايت (SHA-256 قبل == بعد).

## 5. السلسلة الكاملة

- **debug:** `cargo test --offline -j 2` — **312 سطر `test result:`، 4965 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s3.log`). يشمل
  `p2_s3_files_os_controls` (14/14) و`p2_s2_text_controls` (14/14) و
  `p2_s1_collections_controls` (28/28) و`cli_drop_loss_injection` (2/2 في debug).
- **release:** `cargo test --release --offline --no-fail-fast -j 2` — **314 سطر
  `test result:`، 4960 ناجحًا، 2 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_release_p2_s3.log`). الفشلان الوحيدان
  `cli_whole_block_drop_loss_is_unavailable_and_reported` و
  `cli_intra_block_drop_loss_is_unavailable_and_reported`
  (`tests/cli_drop_loss_injection.rs:68`)، كانا محروسين وقتها ببناء debug
  ويمرّان في debug (2/2)، ولا علاقة لهما بـS3؛ أُزيل الحصر في 2026-12-27 فأصبحا
  يمرّان في debug وrelease. يشمل
  `p2_s3_files_os_controls` (14/14) و`p2_s2_text_controls` (14/14) و
  `p2_s1_collections_controls` (28/28) وجميع الاختبارات المثبِّتة المجاورة.

## 5.1 فحوص حواف إضافية غير مسجَّلة كضابط (قراءة/قياس فقط، 2026-12-23)

- **اسم متغير `خطأ` بالضبط:** أثناء إعداد الضوابط قيس أن `متغير خطأ = <تعبير>`
  يُخفَّض كأنه قيمة ثابتة 0 لأن `خطأ`/`خطا`/`فشل`/`Err`/`err` معرَّفة كبنى نتيجة
  في `arena_to_mir.rs` (نحو السطر 11859) و`ast_to_mir.rs`؛ لذلك سُمِّيت متغيرات
  نتائج S3 في الضوابط `رسالة`/`نتيجة_كتابة`/`نتيجة_حذف` بدل `خطأ`. هذا سلوك
  تسمية/نتيجة قائم خارج نطاق S3 ولم يُعدَّل في هذه الشريحة، ويُسجَّل كحدّ مقيس.
- **تطبيع أسماء المحليات في `DropSite`:** `محتوى` تُطبَّع إلى `محتوي` (تطبيع
  `ى`→`ي`)، و`مقروء` تبقى كما هي؛ لذلك يستخدم الضابط 12 أسماء بلا `ى`
  (`نص_مدخل`) لتفادي الاعتماد على التطبيع.
- **`مؤشر_جديد(4)` مع `: مؤشر` (`typed_pointer_var`)**: يفشل على المسارين معًا
  (`rc=1`، بلا تشخيص مطبوع)؛ لم يُغلق في S3 ولم يُستخدم في ضابط ناجح.
- **`مؤشر_إلى_عدد`**: يعيد عنوان heap الفعلي للنتيجة غير الفارغة (قيمة غير صفرية
  غير ثابتة بين التشغيلات)، لذا الضوابط تقارن `!= 0` / `== 0` لا القيمة الرقمية.
- **رسائل الخطأ heap:** `ملف_اكتب_كامل`/`ملف_احذف`/`مجلد_أنشئ` تعيد نص رسالة عربي
  على الفشل؛ الضوابط 2 و6 تفحص `مؤشر_إلى_عدد != 0` وتحرّر الرسالة بـ`تحرير`.
- **مسار العمل:** `مسار_التشغيل_الحالي`/`نظام_مسار_العمل`/`_احصل_مسار_حالي_c`
  متطابقة داخل كل حالة اختبار؛ الفروق بين أطوال مسار Legacy وArena في مجسات سابقة
  سببها اختلاف اسم مجلد العمل المؤقت لا اختلاف العقد.

## 6. البصمات

| الملف | SHA-256 |
|---|---|
| `src/semantic_arena.rs` | `31133585CC428D3B728A26F3FE998268A79C3A8DE4FAFAD0C07A20577F5F6A88` |
| `src/arena_to_mir.rs` | `6FE801F31129EC144F6657AB4D95811DA4B175EAA29E7FB4F5E343682A3931D8` |
| `tests/p2_s3_files_os_controls.rs` | `AEC702A37E2B062F5E83E2536B04F32472FBDE82A07C39CE1DAC9BD671F6D7EB` |
| `tools/mutations/p2-s3-files-os-2026-12-23.json` | `750BFADAD20E2C47F829C2820D3DA4D843E0EF9088A0C1DB383B1622AFD4F798` |
| `docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md` | `DABB142795F9B32709EF4F089BBED4C0ABBCD1BE74B6E5B25CC2A868B487537F` |
| `docs/compiler/AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION.md` | `523B50A2D13AFF7C90EF236745F2C89C9FE67760E6B23E9BBC519630EC8C9306` |
| `docs/compiler/AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.md` | `A22C71A467F4858EDF27CEF1DFB2A02D6301ED4839BCB89F79F37645EDECFF27` |

## 7. الحدود المعلنة (مقيسة، لا مُخفَّفة)

- **كاشف التسريب غير مُفعَّل في الملفات التنفيذية المولَّدة** (لا `shahin_init_memory`
  في IR المولَّد)؛ الضوابط تتحقق من غياب رسالة `MEMORY LEAK DETECTED` لا من توازن
  كومة شامل. عدة مساعدات S3 في `runtime.c` تستخدم `malloc/free` مباشرةً، وبعض
  النتائج النصية/المقابض تعيش حتى نهاية العملية.
- **`موجود` لا يميّز الملف عن المجلد** في واجهة `ملف_موجود` إلا عبر دلالة S3
  المقيسة (1 للملف العادي فقط للمسار النصي)؛ الضابط 1 يختبر ذلك صراحةً.
- **`ملف_اقرأ_سطر` نصّي ولا يعيد بايتات ثنائية مضمَّنة NUL؛** الدالة
  `shahin_file_read_line_result` غير مربوطة بالـABI اللغوي، والضوابط تقتصر على
  نصوص UTF-8 بلا NUL.
- **`شواذّ registry`** المذكورة في §1 (`_فتح_ملف_c` كـ`number`، `_احصل_مسار_حالي_c`
  كـ`string`) موثقة ولا تُغيّر في هذه الشريحة.
- **`commit`/`push` ممنوعان بلا إذن صريح ولم ينفّذهما هذا العمل.** ملاحظة
  provenance: أثناء انتظار سلسلة release التزم وكيل متزامن (Codebuff) ملفات S3
  في commit `1a0b014f` بينما كانت جولتا القياس ما تزالان قيد الإكمال؛ أُكملت
  التوثيق النهائي والقياس في الشجرة الحية دون `commit`/`push` منّا، ولا `VERIFY_OK`
  للشجرة الحية، و`VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط. مهمة S3 لم تمسّ
  تغييرات الوكلاء الآخرين (`compiler_kpi_week1.*` ظلّت معدَّلة من غير هذا العمل).

## 8. التجميد

- اللقطة: `%TEMP%\shahin_snap_live12_20261223` (نسخة كاملة من الشجرة الحية عدا
  `.git`/`target`/أدوات LLVM/`Lang`/`test-tmp`).
- بيان البصمات: `%TEMP%\snap_live12_hashes.txt` لكل ملفات `.rs`.
- التحقق: `expected=573 snapshot=573 live=573` و`diff_count=0` (التفاصيل في
  `MILESTONE_P2_S3.md`).
