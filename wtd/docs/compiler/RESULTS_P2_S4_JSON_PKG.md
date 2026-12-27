# RESULTS — P2/S4: JSON الصارم و`--pkg` المحلي (اختبارات وحدة داخل اللغة + حزم بسيطة)

**التاريخ:** 2026-12-23 · **الشريحة:** P2 / S4 (`جيسون.sha` + `--pkg` CLI) · **الحالة:** مغلقة قياسًا في debug وrelease، مجمّدة محليًا، بلا `commit`/`push` منّا
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 0. ملاحظة المصدر (مقيسة، لا مُخفاة)

تنفيذ JSON الأساسي (`shahin_json_*` في `src/qamar/runtime.c`) والربط في
`src/ast_to_mir.rs`/`src/builtin_registry.rs`، وأوامر `--pkg` في `src/main.rs`
و`src/package_manager.rs` كانت موجودة في الشجرة الحية قبل بدء إغلاق هذه الشريحة
(من عمل متزامن؛ انظر `docs/compiler/STATUS.md` §S4 حيث كانت S4 مسجَّلة كادعاء
تنفيذ غير مغلق). لذلك لا يدّعي هذا الإغلاق تسجيلًا مسبقًا قبل كتابة التنفيذ نفسه؛
ما جُمِّد قبل أي تعديل إنتاجي هو عقد القياس والعيوب الخمسة والضوابط الأربعة عشر وخطة
الطفرات (`docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md`، مع وثيقتَي عيبين لكل عيب
متعدد الأوجه في `AO-P2-S4-JSON-PKG-DEFECT-01..05`).

**ملاحظة تزامن (مقيسة):** أثناء تنفيذ هذا الإغلاق التزم وكيل متزامن (`Codebuff`)
عمل S4 في `f62558a6`، ثم عدّل تهيئة مسارات LLVM/w64devkit في ستة ملفات اختبار
(منها `tests/p2_s4_json_pkg_controls.rs`) في `f34b609e`/`67314d74` لجعلها محمولة
لـCI (قراءة متغيرات البيئة أو جذر المستودع؛ السلوك المقيس واحد). لا تغيّر أي من
تلك الالتزامات الكود الإنتاجي لـS4؛ وبصمة ملف الضوابط في §6 أدناه هي للشجرة
الحالية بعد تلك التعديلات.

## 1. العقد المقيس

- **JSON (`شاهين_جيسون`/`shahin_json_*`):**
  - `جيسون_حلل(text)` يحلل RFC 8259 صارمًا ويعيد `NULL` للفشل: UTF-8 صارم للمدخل
    كله (رفض overlong/surrogates المشفّرة/ما فوق U+10FFFF/المقاطع المقتطعة)، مسافات
    SP/TAB/LF/CR فقط، رفض البيانات الزائدة، الفواصل الزائدة، والهروب غير الصالح.
  - السلاسل: `\" \\ \/ \b \f \n \r \t \uXXXX` فقط؛ رفض محارف التحكم الخام
    `U+0000..U+001F`؛ رفض `\u0000` fail-closed لأن `نص` منتهٍ بـNUL؛ رفض الـhigh
    surrogate المنفرد وlow surrogate المنفرد والزوج غير المكتمل، وقبول الزوج الكامل
    وإخراجه نقطة ترميز UTF-8 صحيحة.
  - الأرقام: قواعد RFC (رفض `01`/`-01`/`+1`/`.5`/`1.`/الأس الناقص)؛ الأعداد الصحيحة
    يجب أن تقع في i64 (`strtoll` باستهلاك كامل ورفض `ERANGE`)؛ العشرية `strtod`
    باستهلاك كامل ورفض `ERANGE` وغير المحدود (`isfinite`)؛ `-0` عدد صحيح 0.
  - العمق محدود بـ64 للتحليل والتسلسل؛ مفاتيح الكائن المكررة: الأخيرة تفوز وترتيب
    الإدراج محفوظ.
  - الأنواع `0=null, 1=bool, 2=number, 3=string, 4=array, 5=object`؛
    `جيسون_احصل_نوع(NULL)=0`؛ `جيسون_احصل_عدد` يعيد `int_val` لعقدة NUMBER فقط و0
    لغيرها (خصوصًا BOOL وNUMBER العشري يعيد `int_val` أي الجزء الصحيح)؛
    `جيسون_احصل_نص` نسخة heap لـSTRING و`""` لغيرها/للمفقود؛ خارج مدى المصفوفة
    `NULL` وطول غير المصفوفة 0؛ `جيسون_نص` يسلسل UTF-8 JSON مع الهروب القياسي،
    والأرقام غير المحدودة تفشل التسلسل، والفشل/`NULL` يعيد النص الحرفي `"null"`
    ولا يُخرج `inf`/`nan` أبدًا.
  - `جيسون_حذف` يحرّر الشجرة؛ `NULL` لا شيء. كاشف التسريب غير مُفعَّل في الملفات
    التنفيذية المولَّدة (حدّ معلن كما في S3).
  - `src/stdlib/جيسون.sha` يبقى خارج `STDLIB_FILES`؛ الربط عبر builtins/ABI.

- **الحزم المحلية (`--pkg` + `PackageManager`):**
  - `shahin.toml` هو البيان في مجلد العمل؛ الحقول بحسب `PackageManifest`.
  - `--pkg init [name]`: ينشئ `shahin.toml` (الاسم افتراضيًا `shahin_app` والإصدار
    `0.1.0`) و`src/main.sha`؛ يرفض استبدال manifest موجود برمز 1 مع بقاء الملف
    بايت-مطابقًا؛ عند تعذّر إنشاء `src` (ملف عادي يحتل المكان) يفشل برمز 1 قبل كتابة
    manifest؛ يحفظ `src/main.sha` الموجود؛ القالب الحالي `دالة رئيسية() -> عدد` +
    `اطبع_نص("مرحبا من شاهين")`؛ `PackageManager::init` والمكتبة وCLI يتشاركان
    العقد/القالب/الرفض.
  - `--pkg add <name> [version]`: يتطلب manifest صالحًا (مفقود/تالف ← 1)؛ اسم ناقص
    ← 2؛ الإصدار الافتراضي `0.1.0`؛ إدراج/استبدال التبعية مع حفظ الحقول الأخرى.
  - `--pkg list`: يتطلب manifest صالحًا؛ يطبع `name = "version"` مرتبة؛ التبعيات
    الفارغة تطبع لا شيء exits 0؛ manifest مفقود/تالف ← 1.
  - `--pkg info`: يتطلب manifest صالحًا؛ يطبع `الاسم: ...` و`الإصدار: ...`؛
    مفقود/تالف ← 1.
  - `--pkg build [--arena]`: يتطلب `shahin.toml` صالحًا (مفقود/تالف ← 1 بتشخيص،
    بلا fallback إلى `src/main.sha`)؛ المدخل `[shahin.binary].path` نسبةٌ لجذر
    المشروع وإلا `src/main.sha`؛ مدخل مفقود ← 1؛ يشغّل نفس مترجم `shahin` على
    المدخل بمجلد عمل جذر المشروع فيُنتج `output.exe` في الجذر ويعيد حالة الابن؛
    الافتراضي Legacy و`--arena` بعد الأمر يُمرَّر للابن فتظهر علامة Arena في stdout.
  - `--pkg test [--arena]`: يتطلب manifest صالحًا (مفقود/تالف ← 1)؛ يكتشف
    `tests/*.sha` المباشرة مرتبة معجميًا؛ لا اختبارات ← رسالة وexit 0؛ يترجم
    وينفّذ كل ملف عبر المترجم بمجلد عمل الجذر؛ 0 نجاح وغير ذلك (صياغة/دلالة/برنامج
    يعيد غير 0) فشل؛ يطبع علامة ✅/❌ لكل ملف والملخص
    `النتيجة: {passed} ناجح، {failed} فاشل`؛ يخرج 0 فقط إذا `failed==0` وإلا 1؛
    `--arena` يُمرَّر لكل ابن.
  - تحقق وسائط `--pkg`: بلا أمر فرعي، أمر مجهول، علم/خيار مجهول، وسائط زائدة
    لـ`list|info|build|test`، أو علمَا مسار لـ`build|test` ← رمز 2 بتشخيص وبلا أي
    أثر على نظام الملفات أو الترجمة.
  - `PackageManager::build` يبقى stub مكتبي ولا يُستخدم كسلطة البوابة؛ سلطة البوابة
    هي `shahin --pkg build` (حدّ معلن).

## 2. العيوب الخمسة المكتشفة والمُصلَحة

سُجِّل كل عيب في وثيقة مستقلة **قبل** تعديل الكود الإنتاجي:

### 2.1 `AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON`

- **القياس قبل الإصلاح (Legacy وArena متطابقان):** `01`/`-01` يُقبلان كـ`1`؛
  `1e999` يُقبل ويُسلسل `inf`؛ `10000000000000000000000` يُشبَع إلى
  `9223372036854775807`؛ `\uD800`/`\uDC00` يُقبلان ويُخرجان بايتات UTF-8 غير صالحة
  (`ED A0 80`/`ED B0 80`)؛ `a\u0000b` يُقتطع صامتًا إلى طول 1 و`"a"`؛ سطر/جدولة
  خام داخل السلسلة يُقبلان؛ ملف JSON ببايتات `"a\xffb"` يُقبل؛ `1e-400` يُقبل؛
  `جيسون_احصل_عدد` على BOOL يعيد 1.
- **الإصلاح:** في `src/qamar/runtime.c`: `#include <errno.h>`؛ `json_utf8_valid`
  الشامل في `shahin_json_parse`؛ رفض محارف التحكم الخام و`\u0000` وlone/low
  surrogates واشتراط الزوج الكامل في `json_parse_raw_string`؛ محلل أرقام صارم
  بقواعد RFC مع `strtoll`/`strtod` واستهلاك كامل و`ERANGE` و`isfinite`؛
  `json_write_node` يفشل على غير المحدود؛ `shahin_json_get_number` لعقدة NUMBER
  فقط.
- **الحارس:** الضوابط 1–6 والطفرات الست الأولى.

### 2.2 `AO-P2-S4-JSON-PKG-DEFECT-02-PKG-INIT-OVERWRITE`

- **القياس قبل الإصلاح:** `--pkg init ثاني` على مشروع قائم يخرج 0 ويطبع النجاح
  ويستبدل `shahin.toml` (`name = "أصلي"` → `"ثاني"`) مع حفظ `src/main.sha`؛ عندما
  يكون `src` ملفًا عاديًا يخرج 0 ويطبع النجاح بينما لا يُنشأ `src/main.sha`
  ويُهمَل خطأ `create_dir_all`؛ و`PackageManager::init` المكتبي يستبدل manifest
  بلا شرط ويستخدم قالبًا قديمًا مختلفًا.
- **الإصلاح:** في `src/package_manager.rs`: ثابت `PROJECT_TEMPLATE` بالقالب الحالي؛
  `PackageManager::init` يرفض manifest موجودًا بـ`PackageError::ManifestExists`،
  ينشئ `src` مع نشر الخطأ، يحفظ `main.sha` الموجود، ويكتب manifest آخرًا؛ إضافة
  `ManifestExists` إلى الـenum و`Display`. في `src/main.rs`: `--pkg init` يفوّض إلى
  `PackageManager::init` ويفشل برمز 1 مع تشخيص.
- **الحارس:** الضابطان 7 و14 والطفرة السابعة.

### 2.3 `AO-P2-S4-JSON-PKG-DEFECT-03-PKG-MANIFEST-IGNORED`

- **القياس قبل الإصلاح:** manifest تالف `[package\nname = "broken"\n` مع
  `src/main.sha`: `--pkg build` يخرج 0 ويطبع `BUILT_DESPITE_BAD_MANIFEST`؛ مع
  `tests/a.sha`: `--pkg test` يخرج 0 ويطبع `1 ناجح، 0 فاشل`؛ بلا `shahin.toml` لكن
  بـ`src/main.sha`: `--pkg build` يخرج 0 ويطبع `BUILT_NOMANI`.
- **الإصلاح:** في `src/main.rs`: `build`/`test` يحمّلان manifest أولًا عبر
  `PackageManifest::from_file` ويفشلان برمز 1 بتشخيص عند الغياب/التلف بلا fallback؛
  `build` يستخرج `[shahin.binary].path` من manifest المحمَّل.
- **الحارس:** الضابطان 10 و12 والطفرة الثامنة.

### 2.4 `AO-P2-S4-JSON-PKG-DEFECT-04-PKG-ROUTE-FLAG-IGNORED`

- **القياس قبل الإصلاح:** `cmd` الابن لـ`--pkg build`/`--pkg test` لا يحمل
  `--arena`؛ فحص المصدر أظهر غياب تمرير المسار، والمسح المباشر أظهر أن
  `--stop-after mir` لا يطبع علامة Arena بينما `--arena --stop-after mir` يطبعها؛
  فطلبات Arena عبر `--pkg` كانت تعطي Legacy صامتًا.
- **الإصلاح:** في `src/main.rs`: `validate_pkg_tail` يقبل `--arena`/`--legacy` بعد
  `build|test` (واحد فقط)؛ المعالج يمرّر `route_flag` إلى `cmd` الابن لـbuild
  وtest ويضبط `current_dir(&cwd)`؛ علامة Arena أصبحت قابلة للفحص عبر `--pkg`.
- **الحارس:** الضوابط 9 و11 و13 والطفرة التاسعة.

### 2.5 `AO-P2-S4-JSON-PKG-DEFECT-05-PKG-TRAILING-ARGS-IGNORED`

- **القياس قبل الإصلاح:** `--pkg init اسم --unknown-flag` يخرج 0 وينشئ المشروع؛
  `--pkg list extra` يخرج 0؛ `--pkg build extra` يخرج 0 ويشغّل المترجم؛
  `--pkg` و`--pkg bogus` كانا يُرفضان برمز 2 مسبقًا.
- **الإصلاح:** في `src/main.rs`: `validate_pkg_tail` جديد يفحص ذيل كل أمر `--pkg`
  (عدد الوسائط، رفض الخيارات المجهولة/الوسائط الزائدة، لـbuild/test خيار مسار
  واحد فقط) ويُستدعى من `validate_cli_args` قبل أي أثر جانبي؛ `--pkg init` CLI
  يفوّض للمكتبة؛ `--pkg info` يقرأ manifest مباشرة.
- **الحارس:** الضابط 13 والضوابط 7–12 للصيغ الصالحة.

## 3. الضوابط (14/14)

الملف: `tests/p2_s4_json_pkg_controls.rs` — كل ضابط JSON يترجم وينفّذ برنامجًا
حقيقيًا عبر `CARGO_BIN_EXE_shahin` و`src/qamar/runtime.c` على المسارين (Legacy
الافتراضي وArena `--arena`)، ويقارن stdout سطرًا بسطر ويتحقق من exit 0 وغياب
`MEMORY LEAK DETECTED`، مع مجلد مؤقت فريد لكل حالة. ضوابط الحزم تستدعي `--pkg`
في مجلدات مؤقتة معزولة، وضوابط build/test تمرّر `--arena` بعد الأمر الفرعي وتفحص
علامة Arena، وbuild تنفّذ `output.exe` مباشرة.

| # | الضابط | ما يغطيه |
|---|---|---|
| 1 | `p2_s4_json_valid_parse_query_stringify_roundtrip_both_routes` | تحليل مستند متداخل عربي + إيموجي بزوج surrogates + كل الهروبات + أنواع/استعلامات وغياب + stringify دقيق + roundtrip |
| 2 | `p2_s4_json_rejects_grammar_violations_both_routes` | 40 مدخلًا مرفوضًا: أصفار بادئة، أرقام/أسس سيئة، فواصل زائدة، فواصل/نقطتان مفقودتان، هروب/hex سيئ، سطر/جدولة خام، فراغ/فارغ، بيانات زائدة، نهاية مبتورة |
| 3 | `p2_s4_json_surrogates_nul_and_invalid_utf8_rejected_both_routes` | رفض lone high/low والأزواج غير المكتملة و`a\u0000b` و`\u0000`؛ قبول الزوج الكامل وroundtrip الإيموجي؛ ملفات UTF-8 غير صالحة (`ff`، overlong `C0 AF`، surrogate مشفّر `ED A0 80`) تُرفض عند التحليل |
| 4 | `p2_s4_json_number_range_and_finite_contract_both_routes` | قبول i64 min/max و`1e308` و`-0`→`0` و`1.5e2`→`150` و`123.5`→`123.5`/`123`؛ رفض تجاوز i64 و`1e999` و`-1e999` و`1e-400`؛ غياب `inf`/`nan`؛ `احصل_عدد` على BOOL = 0 |
| 5 | `p2_s4_json_build_query_and_api_type_contract_both_routes` | `كائن_جديد`/`مصفوفة_جديدة`/بناء وإضافة وتكرار مفاتيح (الأخيرة تفوز) وطول/فهرس/حدود، `كائن_موجود` مع null وغياب، `احصل_نوع`/`احصل_عدد` لأنواع مختلفة، `احصل_نص` لغير النص/المفقود، stringify دقيق |
| 6 | `p2_s4_json_depth_bound_64_both_routes` | قبول عمق 64 مصفوفةً وكائنًا (طول 129)؛ رفض 65؛ تسلسل شجرة بعمق 64 → 65 قوسًا؛ تسلسل شجرة بعمق 65 يفشل إلى `"null"` بلا تعمّق غير محدود |
| 7 | `p2_s4_pkg_init_creates_and_refuses_overwrite_both_routes` | init ينشئ manifest و`src/main.sha` بالقالب الحالي؛ build على المسارين يطبع `مرحبا من شاهين` مع/بلا علامة Arena وينتج `output.exe` يعمل؛ init ثانٍ برمز 1 مع بقاء manifest/`main.sha` بايت-مطابقين؛ حفظ `src/main.sha` موجود؛ `src` ملف عادي → رمز 1 بلا manifest |
| 8 | `p2_s4_pkg_add_list_info_contract_and_errors_both_routes` | add بإصدار صريح/مكرر محدَّث/افتراضي؛ list مرتب؛ info اسم/إصدار؛ وجود الحقول في manifest؛ add بلا اسم → 2؛ manifest مفقود/تالف لأوامر add/list/info → 1 بتشخيص |
| 9 | `p2_s4_pkg_build_multifile_project_one_command_both_routes` | **بوابة الخروج:** مشروع متعدد الملفات (`helpers.sha` و`mathx.sha` بدوال `عام`) عبر `--pkg build` و`--legacy` و`--arena`؛ كلها exit 0 وعلامة Arena فقط مع `--arena` و`output.exe` يطبع `42`/`84` |
| 10 | `p2_s4_pkg_build_manifest_and_binary_entry_contract_both_routes` | manifest مفقود/تالف مع وجود `src/main.sha` → رمز 1 بلا `output.exe` وبلا تشغيل fallback؛ `[shahin.binary].path` مخصص يعمل على المسارين مع العلامة؛ مسار مدخل مفقود → 1 |
| 11 | `p2_s4_pkg_test_in_language_unit_tests_pass_fail_both_routes` | اختباران ناجحان (`A_OK`، `B_OK`) وفاشل (`C_FAIL` يعيد 3): exit 1 و`النتيجة: 2 ناجح، 1 فاشل` وعلامات ✅/❌ والمخرجات؛ إزالة الفاشل → exit 0 و`2 ناجح، 0 فاشل`؛ علامة Arena مع `--arena` فقط |
| 12 | `p2_s4_pkg_test_import_compile_error_and_no_tests_both_routes` | اختبار يستورد `../src/helpers` (`عام`) ينجح؛ اختبار بخطأ صياغة يُحسب فاشلًا وexit 1 و`1 ناجح، 1 فاشل`؛ لا مجلد `tests` → رسالة وexit 0؛ manifest مفقود → 1 بتشخيص يذكر `shahin.toml` |
| 13 | `p2_s4_pkg_cli_rejects_unknown_flags_and_subcommands_both_routes` | 13 حالة: `--pkg`، أمر مجهول، علم/وسائط زائدة لـinit/add/list/info/build/test، علمَا مسار معًا، `--arena` قبل `--pkg` مع وسيط زائد → كلها رمز 2 بتشخيص وبلا أي ملفات ناتجة |
| 14 | `p2_s4_pkg_library_init_contract_both_routes` | `PackageManager::init` على مجلد جديد: manifest + `src/main.sha` يساوي `PackageManager::PROJECT_TEMPLATE`؛ ترجمة/تشغيل القالب على المسارين يطبع `مرحبا من شاهين`؛ init مكرر يعيد `PackageError::ManifestExists` مع بقاء manifest/`main.sha` بايت-مطابقين؛ `src` ملف عادي يفشل بلا manifest |

### القياس

- debug: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s4_controls_debug3.log`).
- release: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s4_controls_release.log`).

### الاختبارات المثبِّتة المجاورة

| الهدف | debug | release |
|---|---|---|
| `p2_s4_json_pkg_controls` | 14 passed; 0 failed | 14 passed; 0 failed |
| `p2_s3_files_os_controls` | 14 passed; 0 failed | 14 passed; 0 failed |
| `p2_s2_text_controls` | 14 passed; 0 failed | 14 passed; 0 failed |
| `p2_s1_collections_controls` | 28 passed; 0 failed | 28 passed; 0 failed |
| `e10_collection_contracts` | 9 passed; 0 failed | 9 passed; 0 failed |
| `ao_g2_diag_diff_10_rows` | 2 passed; 0 failed | 2 passed; 0 failed |
| `m5_diagnostic_surface_baseline` | 5 passed; 0 failed | 5 passed; 0 failed |
| `stdlib_authority_axis` | 6 passed; 0 failed | 6 passed; 0 failed |
| `stdlib_unsupported_boundary` | 7 passed; 0 failed | 7 passed; 0 failed |
| `ownership_signature_axis` | 9 passed; 0 failed | 9 passed; 0 failed |

## 4. بوّابة الطفرات (killed 10/10، restored 10/10)

الكتالوج: `tools/mutations/p2-s4-json-pkg-2026-12-23.json` · التقرير:
`target/mutation_gate/report-p2-s4-json-pkg.json`.

| الطفرة | الملف | الفشل | القاتلون المطابقون | الاستعادة |
|---|---|---|---|---|
| `p2s4-json-leading-zero-accepted` | `src/qamar/runtime.c` | 1 | `p2_s4_json_rejects_grammar_violations_both_routes` | بايت-مطابق |
| `p2s4-json-raw-control-accepted` | `src/qamar/runtime.c` | 1 | `p2_s4_json_rejects_grammar_violations_both_routes` | بايت-مطابق |
| `p2s4-json-lone-surrogate-accepted` | `src/qamar/runtime.c` | 2 | `p2_s4_json_surrogates_nul_and_invalid_utf8_rejected_both_routes` | بايت-مطابق |
| `p2s4-json-nul-escape-accepted` | `src/qamar/runtime.c` | 1 | `p2_s4_json_surrogates_nul_and_invalid_utf8_rejected_both_routes` | بايت-مطابق |
| `p2s4-json-number-overflow-saturates` | `src/qamar/runtime.c` | 1 | `p2_s4_json_number_range_and_finite_contract_both_routes` | بايت-مطابق |
| `p2s4-json-get-number-bool` | `src/qamar/runtime.c` | 2 | `p2_s4_json_build_query_and_api_type_contract_both_routes`، `p2_s4_json_number_range_and_finite_contract_both_routes` | بايت-مطابق |
| `p2s4-pkg-init-overwrites-existing` | `src/package_manager.rs` | 2 | `p2_s4_pkg_init_creates_and_refuses_overwrite_both_routes`، `p2_s4_pkg_library_init_contract_both_routes` | بايت-مطابق |
| `p2s4-pkg-build-ignores-manifest` | `src/main.rs` | 2 | `p2_s4_pkg_build_manifest_and_binary_entry_contract_both_routes`، `p2_s4_pkg_test_import_compile_error_and_no_tests_both_routes` | بايت-مطابق |
| `p2s4-pkg-route-arena-not-propagated` | `src/main.rs` | 5 | `p2_s4_pkg_build_multifile_project_one_command_both_routes`، `p2_s4_pkg_test_in_language_unit_tests_pass_fail_both_routes` | بايت-مطابق |
| `p2s4-pkg-test-exit-ignores-failures` | `src/main.rs` | 2 | `p2_s4_pkg_test_in_language_unit_tests_pass_fail_both_routes`، `p2_s4_pkg_test_import_compile_error_and_no_tests_both_routes` | بايت-مطابق |

- **معايرة مرساة الطفرة الأولى (تسجيل صدق):** النسخة الأولى من
  `p2s4-json-leading-zero-accepted` عطّلت فحص رفض الصفر البادئ فقط، فبقيت الطفرة
  **حيّة (SURVIVED)** لأن فحص البيانات الزائدة في `shahin_json_parse` ما زال يرفض
  `01` (لم يعد المحلل يستهلك الرقم `1` بعد `0`). عُدِّلت المرساة لتستهلك الأرقام
  التالية للصفر البادئ (إعادة إنتاج السلوك المقيس قبل الإصلاح حيث `01`→`1`)،
  فأصبحت **مقتولة**. المراسي الأخرى لم تحتج تعديلًا.
- كل طفرة تكسر ضابطًا مسجلًا وتُستعاد بصمة الملف بايتًا ببايت (SHA-256 قبل == بعد).

## 5. السلسلة الكاملة

- **debug:** `cargo test --offline -j 2` — **313 سطر `test result:`، 4979 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s4.log`). يشمل
  `p2_s4_json_pkg_controls` (14/14) و`p2_s3_files_os_controls` (14/14)
  و`p2_s2_text_controls` (14/14) و`p2_s1_collections_controls` (28/28)
  و`cli_drop_loss_injection` (2/2 في debug) و`p2_real_programs_e2e` (10/10).
- **release:** `cargo test --release --offline --no-fail-fast -j 2` — **313 سطر `test result:`، 4972 ناجحًا،
  2 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p2_s4.log`). الفشلان الوحيدان هما
  `cli_whole_block_drop_loss_is_unavailable_and_reported` و
  `cli_intra_block_drop_loss_is_unavailable_and_reported` في `cli_drop_loss_injection`
  المحروس وقتها ببناء debug (يمرّان في debug) ولا علاقة لهما بـS4؛ أُزيل الحصر في
  2026-12-27 فأصبحا يمرّان في debug وrelease؛ ضوابط S4 **14/14**
  والاختبارات المثبِّتة المجاورة كلها خضراء.

## 6. البصمات

| الملف | SHA-256 |
|---|---|
| `src/qamar/runtime.c` | `55245125F09C26DDA7A99F790B07E3F93F6161A5181D7D2B708BB2A4FBBDCC18` |
| `src/package_manager.rs` | `783B4AB525BC02871C3B2C9FE8EBE357C8D377206B43526E4D709AE6F1629486` |
| `src/main.rs` | `FED6BFD74B2C40FD9C8CACB72CCAC29CFD32584C4D0904D77201CBC8643ADC22` |
| `tests/p2_s4_json_pkg_controls.rs` | `53663449239AB27913C9868AFB35A3DB5695763B6B24F160DFF44D8A639D6B6F` |
| `tools/mutations/p2-s4-json-pkg-2026-12-23.json` | `14A334F66BBBCB96B3501B38EE983A6614DDB74D2CE898FC84E8AD91D177A73E` |
| `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` | `1121623E63E4AD9DAF64F909F3CBF7262DE2E0FED4FA1826D3084D5B6985FED5` |
| `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON.md` | `3B00414A9EFA0B2E1EBA68D285C608B700C3FCE5062A636776F2C4AC10BECA31` |
| `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-02-PKG-INIT-OVERWRITE.md` | `45B97FF16C57E7AE5E7AA458F0B6434B1CAD1BC71D58FA39DD94835D36CA991F` |
| `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-03-PKG-MANIFEST-IGNORED.md` | `6D930121C1FDE3C859B70D38FEFB902532A7B13A08211DE57993A1A2CC389C6D` |
| `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-04-PKG-ROUTE-FLAG-IGNORED.md` | `FC3ECD8B8167BAF41E4AF11F00D6D7061B03A944426705BA528FE945F0E6E102` |
| `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-05-PKG-TRAILING-ARGS-IGNORED.md` | `409EAC1D3837EFBE5E6B04BFC0EEF07CB7C16573F15E23D05EBBEFD4BC37BD1E` |

## 7. الحدود المعلنة (مقيسة، لا مُخفَّفة)

- **عدم تماثل `عام` في الاستيراد (قائم، ليس عيب S4):** استدعاء دالة مستوردة غير
  `عام` يرفضه Legacy بـ`E30010` بينما Arena يضمّن الوحدة ويقبله؛ قبل التسجيل
  المسبق وقيس على الأساس، وبوابة S4 متعددة الملفات تستخدم سطح الوحدات `عام`.
- **`src/stdlib/جيسون.sha` خارج `STDLIB_FILES`:** الربط عبر builtins/ABI كما هو.
- **`PackageManager::build` مكتبيًا stub:** سلطة البوابة هي `shahin --pkg build`.
- **`--pkg` لا يدعم `--arena` قبل `--pkg`** كعلم مسار ممرَّر للأمر الداخلي؛
  الموضع المدعوم والمقيس هو بعد `--pkg build|test`.
- **`\u0000` مرفوض fail-closed** لأن نوع `نص` منتهٍ بـNUL ولا يمثل NUL مضمّنًا.
- **`-0` يُطبَّع إلى `0`** ضمن نموذج العدد الصحيح لـJSON (0).
- **`جيسون_احصل_عدد` على عدد عشري يعيد `int_val` (الجزء الصحيح المحفوظ)** وليس
  التحويل من `float_val`؛ مقيس كجزء من العقد (مثل `1.5`→`1` و`1.5e2`→`150`).
- **كاشف التسريب غير مُفعَّل في الملفات التنفيذية المولَّدة** (حدّ معلن كما في S3)؛
  الضوابط تفحص غياب `MEMORY LEAK DETECTED` ولا تدّعي توازن كومة شاملًا.
- **`commit`/`push` ممنوعان بلا إذن صريح ولم ينفّذهما هذا العمل.** أي تغييرات
  متزامنة من وكلاء آخرين (مثل `compiler_kpi_week1.*`) لم تُلمس من هذا العمل.
- لا `VERIFY_OK` للشجرة الحية؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط.

## 8. التجميد

- **المجمّد المحلي:** `%TEMP%\shahin_snap_live13_20261223` · **البيان:** `%TEMP%\snap_live13_hashes.txt`
- **العدد:** **575/575** ملف `.rs`؛ `verify`: `expected=575 snapshot=575 live=575` و`diff_count=0` (لا نقص/زيادة/اختلاف).
- **غير المُدرَج في البيان:** `.git` و`target` وtoolchains (`clang+llvm-...`، `w64devkit`، `dummy_libs`، `Lang`، `test-tmp`) — كما في أداة التجميد.
- **ملاحظة تزامن:** البيان يلتقط الشجرة الحية وقت التجميد بما فيها تعديلات الوكلاء المتزامنين على ملفات اختبار (تحويل مسارَي `TEMP`/`TMP` إلى `std::env::temp_dir()`) وملفات KPI؛ لم تُلمس هذه الملفات من عمل S4.
- `VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط، وليس الشجرة الحية؛ لا `commit`/`push` من هذا العمل.
