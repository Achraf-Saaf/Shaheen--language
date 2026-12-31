# RESULTS — P3/F1: عقد `خارجي` C-bound الكامل وربط مكتبة C حقيقية (SQLite)

**التاريخ:** 2026-12-25 · **الشريحة:** P3 / F1 (`خارجي` + `--link-lib`/`--link-dir` + SQLite) ·
**الحالة:** مغلقة قياسًا في debug وrelease مع فجوة سابقة لنا مقيسة ومعلنة
(`m5_diagnostic_surface_baseline`)؛ لا عتبة خُفِّفت ولا اختبار عُلِّق.
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة** (P3/F1 ليس P3/P5).

## 0. التسجيل المسبق المجمّد

- **الوثيقة:** `docs/compiler/AO-P3-F1-EXTERN-C-ABI-PREREG-01.md` — جُمِّدت قبل أي تعديل
  إنتاجي لهذه الشريحة وقبل إضافة ضوابط F1 وكتالوج الطفرات.
- **SHA-256 (متحقق في الشجرة الحية):**
  `6874F5419D19B7F708EB947A4EFB37DDF840DD223AA939074E858549CF0B8EBC`
  (لم تُعدَّل الوثيقة بعد التجميد).
- **العقد المجمّد** كما في §1 من التسجيل: صيغة `خارجي "<رمز C>" [دالة] اسم(params) [-> نوع]`،
  جدول ABI مغلق fail-closed، `declare` لكل رمز C مستخدم، خرائط الإرجاع/الفراغ بمفتاح رمز C
  الدقيق على المسارين، C-bound يبقى `UnsafeFunction`، تحويلات ABI صريحة بلا `bitcast`،
  `--link-lib`/`--link-dir` قابلان للتكرار ومع تمرير إلى ابن `--pkg build|test`، ورفض
  القيم الفارغة/المبدوءة بـ`-` برمز خروج 2 بلا آثار.
- **العيوب الأساسية المقيسة قبل الإصلاح (كما في التسجيل المسبق):** G1 لا `declare` لأي
  `خارجي`؛ G2 لا ربط برمز C صريح ولا هروب من `NameSanitizer`/`w_`؛ G3 لا خيارات ربط
  مكتبات في `compile_to_exe`؛ G4 `%%N` في قالبَي تحويل إرجاع `عدد32`/`Int32` في
  `src/mir_to_ir.rs` يُفشل `llc`.

## 1. ما نُفِّذ ومُدَّع بقياس

- **صيغة C-bound والتحقق من الرمز (Legacy + Arena):** `src/parser.rs` يقبل النص
  الحرفي الاختياري عقب `خارجي` ويربطه بـ`ExternStatement`، ويرفض كل رمز ليس
  `[A-Za-z_][A-Za-z0-9_]*` بخطأ صياغة على المسارين (فارغ، يبدأ برقم، `-`، `.`، مسافة،
  `/`، سطر جديد، غير ASCII)؛ `خارجي` بلا نص يحتفظ بالسلوك القديم.
- **جدول ABI المغلق:** `src/semantic/mod.rs::is_c_abi_param_type`/`is_c_abi_return_type`
  و`is_c_abi_param_annotation`/`is_c_abi_return_annotation` و`src/semantic_arena.rs::
  validate_c_abi_types`/`is_c_abi_param_kind`/`is_c_abi_return_kind` وفروع
  `is_c_abi_param_annotation`/`is_c_abi_return_annotation` (إضافة `"void"` في
  `type_name_to_kind`) تقبل فقط:
  `عدد|عدد64|i64`→`i64`، `عدد32|i32`→`i32`، `عشري|عشري64|f64`→`double`،
  `نص|مؤشر`→`i8*`، وإرجاع محذوف/`فراغ`/`فارغ`/`void`→`void`. كل ما عدا ذلك يُرفض
  fail-closed على المسارين برسالة تذكر `C ABI` و`غير مدعوم` (`E20003`)، بلا `output.exe`.
- **الخفض (Legacy + Arena):** `src/ast_to_mir.rs` و`src/arena_to_mir.rs` يمرّران خريطة
  رمز C الدقيق للدوال C-bound؛ `get_c_runtime_name` لا يُطبَّق على أي رمز C-bound ولا
  تُضاف بادئة `w_`، بينما الدوال العادية غير C-bound تحتفظ بالسلوك السابق.
- **توليد IR:** `src/mir_to_ir.rs`:
  - `add_c_extern_declarations` / `validate_c_extern_symbols` يُصدران
    `declare <ret> @<symbol>(<types>)` لكل رمز C مستخدم، مع dedupe للتعريف المطابق ورفض
    fail-closed للتعارض، وبلا `[تحذير ربط]` كاذب.
  - `declared_call_return_ir` و`shahin_type_to_ir` وخرائط الإرجاع/الفراغ مفتاحها رمز C
    الدقيق، فتظهر `call void` و`call i64`/`i32`/`double`/`i8*` بالأنواع المعلنة.
  - إرسال المعاملات بأنواع ABI المعلنة وتحويلات lossless صريحة (`trunc`/`zext`/`sext`)
    ورفض pointer↔integer/aggregate fail-closed؛ تحويل نتيجة الإرجاع بتحويل قانوني لا
    `bitcast`.
  - **إصلاح G4** (ملتزم في `da5cdaab`): قالبا التحويل `i64→i32`/`i32→i64` يستخدمان `%N`
    لا `%%N`؛ الضابط 6 يتحقق من غياب `%%` ومن قيم `trunc/zext` الصحيحة.
- **خيارات الربط:** `src/main.rs::is_explicit_link_lib_path` و`validate_cli_args`/
  `validate_pkg_tail`/`real_main`:
  - `--link-lib <NAME|PATH>` و`--link-dir <DIR>` قابلان للتكرار في CLI وبعد
    `--pkg build|test` مع تمريرهما للابن؛ القيم الفارغة/المبدوءة بـ`-`/المفقودة تُرفض
    برمز خروج 2 قبل أي أثر أو بناء.
  - الاسم البسيط → `-l<name>`؛ المسار أو اللاحقة `.a/.lib/.o/.dll/.def` → ملف صريح
    مطلق نسبةً لـcwd (يسمح بالمسافات للمسار الصريح فقط)؛ `--link-dir` → `-L<abs>`.
  - تُضاف مدخلات المستخدم بعد مكتبات runtime مع بقاء `-static`، ولا يُعاد تفسير مسار
    كعلم؛ بناء C-bound بلا مكتبة تحوي رمزه يفشل عند الرابط fail-closed.
- **الملكية:** تواقيع `خارجي` تُسجَّل قبل تحليل الأجسام على المسارين (شاملة C-bound)؛
  معاملات C borrowed عند الحد، ونتائج `مؤشر` مؤشرات خام غير مالكة؛ لا تحرير مزدوج ولا
  `MEMORY LEAK DETECTED` في الضوابط.

## 2. الضوابط الـ12 (`tests/p3_f1_extern_c_abi_controls.rs`)

- **SHA-256 للملف:** `8CF6252A53BD70F836E6A3D0051EDF508CCC1891E9803995E8B423A74A648F31`
  (1201 سطرًا؛ 12 اختبارًا بأسماء التسجيل المسبق).
- كل ضابط يستدعي `env!("CARGO_BIN_EXE_shahin")` في البروفايل الجاري (لا مسار
  `target/debug` ثابت ولا حلقة debug/release داخل الاختبار)، ثم يُشغَّل الاختبار مرة في
  debug ومرة في release عبر الأداة.
- **النتيجة debug:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 filtered out;
  finished in 166.60s` (`%TEMP%\f1_ctrl_debug_full.txt`).
- **النتيجة release:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 filtered out;
  finished in 162.71s` (`%TEMP%\f1_ctrl_release_full.txt`).

| # | الضابط | ما يقيسه (Legacy + Arena) |
|---|---|---|
| 1 | `p3_f1_c_abi_scalar_pointer_names_both_routes` | مكتبة C محلية ساكنة تغطي `i64`/`i32`/`double`/`char*`/`void*`/`void` ورمزًا بحروف كبيرة/رقم/`_`؛ إخراج `10000000015`، `39`، `10.000000`، `5`، `15`؛ `declare` بالرمز الحرفي بلا `w_` وبلا `[تحذير ربط]` |
| 2 | `p3_f1_sqlite_real_library_e2e_both_routes` | توليد import library من `winsqlite3.dll` في مجلد مؤقت، `sqlite3_open(":memory:")`، إنشاء/إدراج/قراءة `42`، `sqlite3_libversion_number` (≥3000000)، `sqlite3_close`؛ الإخراج `0,1,0,0,0,1,100,42,0,0`, بلا تسريب |
| 3 | `p3_f1_unsupported_c_types_rejected_both_routes` | جدول أنواع C ABI غير المدعومة (`منطقي`/`حرف`/`بايت`/`عشري32`/مصفوفة/بنية/مرجع/`مؤشر<...>`/generic/غير معروف/عائد مجمع) يُرفض على المسارين برسالة تذكر C ABI وبلا `output.exe` |
| 4 | `p3_f1_invalid_c_symbol_and_syntax_rejected_both_routes` | جدول رموز C غير الصالحة يُرفض على المسارين بلا `output.exe`؛ رمز صالح يحوي `_`/أحرفًا كبيرة/أرقامًا يُقبل |
| 5 | `p3_f1_unsafe_and_call_type_contract_both_routes` | نداء C-bound خارج `غير_آمن` مرفوض، وعدد معاملات/نوع خاطئ مرفوض على المسارين؛ النداء الصحيح داخل `غير_آمن` يعمل |
| 6 | `p3_f1_i32_return_and_arg_abi_casts_both_routes` | G4: `جمع32` يعيد `5` وتخرج IR بلا `%%` مع `trunc/zext` صالحة؛ دالة C بـ`int32_t` تعمل مع `عدد32`؛ الإخراج `30,5,1,61` |
| 7 | `p3_f1_missing_c_symbol_fails_at_link_both_routes` | رمز C-bound غائب عن المكتبات (أو مكتبة صالحة بلا `--link-lib`) يفشل عند الربط على المسارين بلا `output.exe` قابل للتشغيل |
| 8 | `p3_f1_link_cli_options_and_rejection_both_routes` | رفض `--link-lib`/`--link-dir` بقيمة مفقودة/فارغة/مبدوءة بـ`-` (بما فيها `-Wl,...`) وخيار مجهول برمز 2 قبل أي أثر؛ قبول خيارات ربط متكررة صالحة |
| 9 | `p3_f1_link_lib_explicit_path_and_link_dir_forms_both_routes` | الربط عبر `--link-dir <dir> --link-lib <name>` وعبر `--link-lib <path-to-.a>` النسبي والمطلق على المسارين |
| 10 | `p3_f1_pkg_build_test_propagate_link_options_both_routes` | حزمة مؤقتة (`shahin.toml`/`src/main.sha`/`tests/`) تستدعي رمز C: `--pkg build|test` مع خيارات الربط تنجح مع `--arena` وعلامته، ورفض خيارات الربط غير الصالحة برمز 2 بلا ناتج بناء |
| 11 | `p3_f1_ordinary_extern_and_stdlib_unaffected_both_routes` | `خارجي` عادي (`طول_نص`→`shahin_strlen`) وعمليات prelude تعمل بالربط القديم على المسارين؛ الإخراج `5,2,1,2` |
| 12 | `p3_f1_pointer_ownership_no_leak_both_routes` | قراءة/كتابة فتحة 8 بايت عبر `مؤشر` مع `ذاكرة_احصل`/`مؤشر_عين`/`ذاكرة_أرجع` وتحرير مرة واحدة؛ الإخراج `5,12,12,24`، بلا `MEMORY LEAK DETECTED` وبلا خطأ ملكية |

## 3. بوابة الطفرات

- **الكتالوج:** `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json`
  (SHA-256: `2B1640510A28439B79E6BF16F8FE6021C1C88626A173EAFE10791BDB9AFE6870`).
- **التحقق المسبق:** `--verify-only` → 9/9 مرساة سليمة (`anchor=1/1`).
- **التنفيذ:** `python tools/source_mutation_gate.py --manifest tools/mutations/p3-f1-extern-c-abi-2026-12-24.json --run`
  → **killed 9/9، restored 9/9** بايت-مطابق (SHA-256 قبل==بعد لكل ملف)، dry-run 0؛
  السجل `%TEMP%\mut_full.txt` والتقرير `target/mutation_gate/report.json`.

| # | الطفرة | الملف | الضابط القاتل |
|---|---|---|---|
| 1 | `p3f1-parser-drops-c-symbol` | `src/parser.rs` | `p3_f1_c_abi_scalar_pointer_names_both_routes` |
| 2 | `p3f1-legacy-call-name-not-mapped` | `src/ast_to_mir.rs` | `p3_f1_c_abi_scalar_pointer_names_both_routes` |
| 3 | `p3f1-arena-call-name-not-mapped` | `src/arena_to_mir.rs` | `p3_f1_c_abi_scalar_pointer_names_both_routes` |
| 4 | `p3f1-no-declare-emitted` | `src/mir_to_ir.rs` | `p3_f1_c_abi_scalar_pointer_names_both_routes` |
| 5 | `p3f1-unsupported-c-type-accepted` | `src/semantic/mod.rs` | `p3_f1_unsupported_c_types_rejected_both_routes` |
| 6 | `p3f1-link-libs-dropped` | `src/qamar/compile.rs` | `p3_f1_c_abi_scalar_pointer_names_both_routes` |
| 7 | `p3f1-i32-return-double-percent` | `src/mir_to_ir.rs` | `p3_f1_i32_return_and_arg_abi_casts_both_routes` |
| 8 | `p3f1-pkg-link-options-dropped` | `src/main.rs` | `p3_f1_pkg_build_test_propagate_link_options_both_routes` |
| 9 | `p3f1-invalid-symbol-accepted` | `src/parser.rs` | `p3_f1_invalid_c_symbol_and_syntax_rejected_both_routes` |

## 4. السلسلة الكاملة debug

- **الأمر:** `cargo test --offline --no-fail-fast -j 2` (سجل
  `%TEMP%\full_chain_debug_p3_f1_c.log`).
- **النتيجة من أسطر `test result:`:** **324 سطرًا، 5036 ناجحًا، 3 فاشل، 51 متجاهَلًا**.
- **الاختبارات الحساسة العشر (كما في تسجيل S4):**

| الاختبار | نتيجة debug |
|---|---|
| `ao_g2_diag_diff_10_rows` | 2/2 ok |
| `m5_diagnostic_surface_baseline` | **2 ناجح، 3 فاشل** (الفجوة المقيسة §5) |
| `stdlib_unsupported_boundary` | 7/7 ok |
| `stdlib_authority_axis` | 6/6 ok |
| `ownership_signature_axis` | 9/9 ok |
| `e10_collection_contracts` | 9/9 ok |
| `p2_s1_collections_controls` | 28/28 ok |
| `p2_s2_text_controls` | 14/14 ok |
| `p2_s3_files_os_controls` | 14/14 ok |
| `p2_s4_json_pkg_controls` | 14/14 ok |

- **اختبارات F1 المرافقة في debug (كلها خضراء):** `p3_f1_extern_c_abi_controls` 12/12،
  `p3_f1_parser_extern_c_abi` 5/5، `p3_f1_semantic_extern_c_abi` 4/4،
  `p3_f1_lowering_extern_c_abi` 2/2، `p3_f1_cli_link_options` 6/6،
  `p3_f1_builtin_pointer_return` 3/3، `p3_g4_i32_return_cast` 9/9،
  `p3_integer_width_audit_controls` 9/9.
- **الفشل الوحيد:** الاختبارات الثلاثة في `m5_diagnostic_surface_baseline` وهي فجوة
  سابقة لنا (§5)؛ لا اختبار F1 ولا اختبار حساس آخر فشل.

## 5. الفجوة المقيسة: `m5_diagnostic_surface_baseline` (سابقة لـF1)

- **الفشل الثلاثة في debug:** `legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1`
  (`left: 34`, `right: 56` لصفوف `compiler/lexer.sha`)،
  `field_access_family_is_a_legacy_fact_the_arena_never_reports` (`left: 8`,
  `right: 30` لحقول Legacy)، `arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them`
  (`left: 34`, `right: 56`). أي أن مسار Legacy يعطي 34 صفًا/8 حقول بدل 56/30.
- **إثبات السابقة (worktree نظيف عند `ef7e39a4` دون تعديلات F1):** نفس النتيجة 34/8
  على `compiler/lexer.sha` في Legacy.
- **Bisect على التزامات الآخرين:**
  `9c60ab61` = 56/30، `d0062171` = 56/30، `ee0496d6` = 56/30، ثم
  `e60c0afa` = 34/8، و`f7ef2d61` = 34/8، و`ef7e39a4` = 34/8.
  السبب التزام `e60c0afa` («refactor: simplify assignment type-check, keep declared
  type») لعامل متزامن، لا عمل F1.
- **القرار:** تُسجَّل فجوة سابقة مقيسة ومعلنة في `RESULTS`/`STATUS`/`TODO`/`MASTER`؛
  لم يُعدَّل عمل الآخرين ولم تُخفَّف عتبة `m5` (تبقى 56/30). لا يُدَّعى في هذه الشريحة
  إغلاق فجوة `m5` ولا يُخفى فشلها.

## 6. السلسلة الكاملة release

- **الأمر:** `cargo test --release --offline --no-fail-fast -j 6` مع
  `CARGO_TARGET_DIR=%TEMP%\shahin_release_check` وسجل `%TEMP%\full_chain_release_p3_f1.log`
  (رمز الخروج 101).
- **النتيجة من أسطر `test result:`:** **325 سطرًا، 5030 ناجحًا، 16 فاشلًا، 51 متجاهَلًا**.
- **ضوابط F1 في السلسلة الكاملة release:** `p3_f1_extern_c_abi_controls` **12/12**،
  والاختبارات المرافقة كلها خضراء: `p3_f1_parser_extern_c_abi` 5/5،
  `p3_f1_semantic_extern_c_abi` 4/4، `p3_f1_lowering_extern_c_abi` 2/2،
  `p3_f1_cli_link_options` 6/6، `p3_f1_builtin_pointer_return` 3/3،
  `p3_g4_i32_return_cast` 9/9، `p3_integer_width_audit_controls` 9/9؛ ويؤكد التشغيل
  المستقل السابق 12/12 في `%TEMP%\f1_ctrl_release_full.txt`.
- **الاختبارات الحساسة العشر في release:** كلها خضراء عدا `m5_diagnostic_surface_baseline`
  (**2 ناجح، 3 فاشل**، الفجوة السابقة §5): `ao_g2_diag_diff_10_rows` 2/2،
  `stdlib_unsupported_boundary` 7/7، `stdlib_authority_axis` 6/6،
  `ownership_signature_axis` 9/9، `e10_collection_contracts` 9/9،
  `p2_s1_collections_controls` 28/28، `p2_s2_text_controls` 14/14،
  `p2_s3_files_os_controls` 14/14، `p2_s4_json_pkg_controls` 14/14.
- **تفصيل الفشل الـ16 (لا فشل في أي اختبار F1):**
  - **2** في `cli_drop_loss_injection` (`cli_intra_block_drop_loss_is_unavailable_and_reported`،
    `cli_whole_block_drop_loss_is_unavailable_and_reported`): كانا محكومين وقتها ببناء
    debug ويفشلان في release فقط كما في سلاسل P2/S4 (يمرّان في debug)؛ أُزيل الحصر في
    2026-12-27 فأصبحا يمرّان في debug وrelease.
  - **3** في `m5_diagnostic_surface_baseline`: الفجوة السابقة المقيسة (§5)؛ أُصلحت
    المتوقعات إلى المقيس 34/8 في 2026-12-27.
  - **11** في `p3_f4_rust_cdylib_controls`: هدف اختبار أضافه وكيل F4 المتزامن أثناء تشغيل
    السلسلة (غير موجود في سلسلة debug ذات 324 سطرًا)؛ اختباراته الداخلية تشغّل
    `cargo build --release` لمنصة Rust cdylib فترث `CARGO_TARGET_DIR` الخاص بنا
    (`%TEMP%\shahin_release_check`)، وتُخرج `f4rust.dll` إلى
    `%TEMP%\shahin_release_check\release\f4rust.dll` (متحقق: الملف موجود هناك) بدل
    `<temp>\rustlib\target\release\` الذي يتوقعه الاختبار، فيفشل بـ`dll not produced for
    f4rust` (نجح اختبار F4 العادي 1/1 وفشل 11). هذا قيد تشغيل لاختبار F4 المتزامن وليس
    عيبًا في F1، ولم يُعدَّل اختبار F4 ولا إنتاجه.

## 7. التجميد

- **المجمّد المحلي:** `%TEMP%\shahin_snap_live14_20261225` · **البيان:**
  `%TEMP%\snap_live14_hashes.txt`.
- **العدد:** **587/587** ملف `.rs`؛ `verify`: `expected=587 snapshot=587 live=587`
  و`diff_count=0` (لا نقص/زيادة/اختلاف).
- **المستثنى من البيان:** `.git`، `target`، `clang+llvm-...`، `dummy_libs`، `w64devkit`،
  `Lang`، `test-tmp` (كما في أداة التجميد).
- **ملاحظة تزامن:** التقط التجميد الشجرة الحية بعد التزام F4 المتزامن `e273933e` (يشمل
  `tests/p3_f4_rust_cdylib_controls.rs` ووثائقي F4) مع استعادة تعديلات F1 الإنتاجية
  والاختبارية المطابقة للهاشات المقيسة؛ لم تُلمس ملفات الآخرين.

## 8. الالتزام والدفع

- بعد التجميد التزمت الشريحة على الفرع `tmp-linux-check` في التزام واحد يشمل ملفات F1
  الإنتاجية (`src/main.rs`، `src/mir_to_ir.rs`، `src/semantic/mod.rs`،
  `src/semantic_arena.rs`)، الضوابط (`tests/p3_f1_extern_c_abi_controls.rs`)، كتالوج
  الطفرات (`tools/mutations/p3-f1-extern-c-abi-2026-12-24.json`)، والوثائق
  (`RESULTS`/`MILESTONE`/`STATUS`/`TODO`/`MASTER`)، ثم دُفعت إلى
  `origin tmp-linux-check` عبر `git -C D:\wtd push origin tmp-linux-check`.
- أُضيفت المسارات صراحةً؛ لم تُدرج ملفات عمل الوكلاء غير الملتزمة ولم يُعدَّل أي ملف
  بعد التجميد غير ملفات Markdown (لا تؤثر في بيان `.rs`).

## 9. الحدود المعلنة (كما جُمِّدت، بلا تخفيف)

- **سطح ABI المغلق:** فقط `i64`/`i32`/`double`/`i8*` (`نص`/`مؤشر`) وإرجاع `void`؛ لا
  `f32` ولا bool/char/byte ولا بنى/مصفوفات/مراجع/generics/variadics/callbacks ولا
  اصطلاح نداء غير الافتراضي؛ غير المدعوم يُرفض fail-closed.
- **لا schema/headers/autolink:** المترجم لا يحلل ترويسات C ولا يكتشف المكتبات ولا
  يربط تبعيات `shahin.toml` تلقائيًا؛ المستخدم يزوّد رمز C الدقيق و`--link-lib`/
  `--link-dir` (وبوابات Windows تولّد import library بـ`gendef`/`dlltool` في مجلد مؤقت).
- **الملكية عند حد C مسؤولية صريحة للمبرمج:** قيم `مؤشر` مؤشرات خام غير مالكة؛ كائنات
  C تُحرَّر عبر API الخاص بها (`sqlite3_finalize`/`sqlite3_close`)؛ لا finalizer/GC.
- **`خارجي` العادي:** يحتفظ بالخفض/الربط القديم وG1 مُصلَح لـC-bound عبر `declare`؛
  لا تغيير في prelude أو `stdlib_authority`.
- **منصة قياس SQLite:** `winsqlite3.dll` الحقيقي على ويندوز؛ مسار غير ويندوز في الضابط
  يستخدم مكتبة C خارجية بالعقد نفسه؛ لا تبعية SQLite/شبكة في المترجم أو البناء.
- **موضع خيارات `--pkg`:** بعد `--pkg build|test`؛ رفض القيم المبدوءة بـ`-` لمنع حقن
  أعلام الرابط؛ الاسم البسيط يمر عبر `-l<name>` والمسار الصريح كملف.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة؛** هذه شريحة P3/F1 فقط
  وليست إغلاق P3 (F2/F3 ما زالت ادعاءات تنفيذ/عمل مفتوح كما في `STATUS`، وF4 شريحة
  أخرى مغلقة قياسًا من وكيل متزامن وليست جزءًا من قياس F1).

## 10. الملفات

- **التسجيل المسبق:** `docs/compiler/AO-P3-F1-EXTERN-C-ABI-PREREG-01.md` (مجمّد).
- **الوثائق:** `docs/compiler/RESULTS_P3_F1_EXTERN_C_ABI.md`، `MILESTONE_P3_F1.md`،
  `docs/compiler/STATUS.md`، `TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`.
- **الاختبار والطفرات:** `tests/p3_f1_extern_c_abi_controls.rs`،
  `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json`،
  `tests/p3_f1_parser_extern_c_abi.rs`، `tests/p3_f1_semantic_extern_c_abi.rs`،
  `tests/p3_f1_lowering_extern_c_abi.rs`، `tests/p3_f1_cli_link_options.rs`،
  `tests/p3_f1_builtin_pointer_return.rs`، `tests/p3_g4_i32_return_cast.rs`،
  `tests/p3_integer_width_audit_controls.rs`.
- **الكود الإنتاجي المعدَّل من هذا العمل:** `src/main.rs`، `src/mir_to_ir.rs`،
  `src/semantic/mod.rs`، `src/semantic_arena.rs` (إضافةً إلى `src/parser.rs`،
  `src/ast_to_mir.rs`، `src/arena_to_mir.rs`، `src/qamar/compile.rs` في التزامات
  سابقة/متزامنة تغطيها الضوابط والطفرات؛ `da5cdaab` لإصلاح G4).
