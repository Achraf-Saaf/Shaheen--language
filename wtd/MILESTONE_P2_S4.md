# MILESTONE — P2/S4: JSON الصارم و`--pkg` المحلي (بوابة: مشروع متعدد الملفات بأمر واحد)

**التاريخ:** 2026-12-23 · **الحالة:** مغلقة قياسًا في debug وrelease، مجمّدة محليًا دون `commit` منّا · **`CAUTION` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| محلل JSON صارم RFC 8259 (UTF-8 صارم، أرقام، هروب، تحكم خام) | مُغلق | الضوابط 1–4 والطفرات 1–5 |
| Surrogate pairs والنقطتان/`\u0000` والرفض fail-closed | مُغلق | الضابطان 3–4 والطفرتان 3–4 |
| حدود i64/float المحدود ورفض `inf`/`nan` في التسلسل | مُغلق | الضابط 4 والطفرة 5 |
| عقد الأنواع والاستعلامات و`احصل_عدد` لـNUMBER فقط | مُغلق | الضابطان 4–5 والطفرة 6 |
| بناء/إضافة/تكرار مفاتيح (الأخيرة تفوز) وstringify/roundtrip | مُغلق | الضابطان 1 و5 |
| حد العمق 64 تحليلًا وتسلسلًا | مُغلق | الضابط 6 |
| `--pkg init` ينشئ القالب ولا يستبدل manifest ويحفظ `main.sha` ويفشل عند `src` ملفًا | مُغلق | الضابطان 7 و14 والطفرة 7 |
| `--pkg add/list/info` وعقود الأخطاء و`add` بلا اسم | مُغلق | الضابط 8 |
| **بوابة الخروج: مشروع متعدد الملفات يُبنى بأمر واحد** على Legacy وArena | **مغلق** | الضابطان 9 و11 والطفرتان 8–10 |
| manifest مفقود/تالف fail-closed و`[shahin.binary].path` ومدخل مفقود | مُغلق | الضابطان 10 و12 والطفرة 8 |
| `--pkg test` اختبارات وحدة داخل اللغة ناجحة/فاشلة وملخص وexit code | مُغلق | الضابطان 11 و12 والطفرتان 9–10 |
| استيراد `../src/helpers` العام، خطأ صياغة، لا اختبارات، manifest مفقود | مُغلق | الضابط 12 |
| رفض أعلام/أوامر/وسائط `--pkg` المجهولة برمز 2 بلا آثار | مُغلق | الضابط 13 |
| تمرير `--arena` لـbuild/test وظهور علامة Arena | مُغلق | الضابطان 9 و11 والطفرة 9 |
| القالب الحالي مشترك بين المكتبة وCLI | مُغلق | الضابطان 7 و14 |
| حساسية الضوابط | 10/10 طفرات كاسرة | 6 في `runtime.c` + 1 في `package_manager.rs` + 3 في `main.rs` |
| السلسلة الكاملة debug | خضراء | 313 سطر `test result:`، 4979 ناجحًا، 0 فاشل، 51 متجاهَلًا |
| السلسلة الكاملة release | 2 فاشل متوقع وقتها (حصر debug) | 313 سطر `test result:`، 4972 ناجحًا، 2 فاشل، 51 متجاهَلًا (قياس تاريخي)؛ الفشلان آنذاك في `cli_drop_loss_injection`؛ أُزيل حصر debug في 2026-12-27 فأصبحا يمرّان debug وrelease |
| التجميد | مُنفَّذ | `live13` — 575/575 `.rs`، `diff_count=0` |

## القياس

- **الضوابط:** `tests/p2_s4_json_pkg_controls.rs` — **14/14** في debug و**14/14** في
  release. ضوابط JSON تُترجم وتنفّذ عبر `shahin` و`runtime.c` على Legacy
  و`--arena` وتقارن stdout ولا تسمح بـ`MEMORY LEAK DETECTED`؛ ضوابط الحزم تستدعي
  `--pkg` في مجلدات مؤقتة معزولة.
- **السلسلة الكاملة debug:** `cargo test --offline -j 2` — 313 سطر `test result:`،
  **4979 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s4.log`)؛
  يشمل `p2_s4_json_pkg_controls` 14/14.
- **السلسلة الكاملة release:** `cargo test --release --offline --no-fail-fast -j 2` —
  313 سطر `test result:`، **4972 ناجحًا، 2 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_release_p2_s4.log`)؛ الفشلان الوحيدان آنذاك في
  `cli_drop_loss_injection` المحروس وقتها ببناء debug (يمرّان debug) ولا علاقة لهما
  بـS4، وضوابط S4 14/14 والاختبارات المثبِّتة المجاورة خضراء؛ أُزيل الحصر في 2026-12-27
  فأصبح الاختباران يمرّان في debug وrelease.
- **الطفرات:** `tools/mutations/p2-s4-json-pkg-2026-12-23.json` — **killed 10/10،
  restored 10/10** بايت-مطابق (`target/mutation_gate/report-p2-s4-json-pkg.json`).
  الطفرة الأولى عُويرت بعد أن بقيت حية بمرساة أضيق (فحص الصفر البادئ فقط) لأن فحص
  البيانات الزائدة كان ما زال يرفض `01`.
- **الإصلاحات الإنتاجية:** `src/qamar/runtime.c` (JSON صارم)،
  `src/package_manager.rs` (`PROJECT_TEMPLATE`، رفض الاستبدال، `ManifestExists`،
  إنشاء `src` بنشر الخطأ)، `src/main.rs` (`validate_pkg_tail`، تحميل manifest في
  build/test، تمرير المسار، init عبر المكتبة).
- **الاختبارات المثبِّتة المجاورة (debug وrelease):** `p2_s3_files_os_controls`
  14/14، `p2_s2_text_controls` 14/14، `p2_s1_collections_controls` 28/28،
  `e10_collection_contracts` 9/9، `ao_g2_diag_diff_10_rows` 2/2،
  `m5_diagnostic_surface_baseline` 5/5، `stdlib_authority_axis` 6/6،
  `stdlib_unsupported_boundary` 7/7، `ownership_signature_axis` 9/9.

## الحدود (مقيسة، لا مُخفَّفة)

- عدم تماثل `عام` في الاستيراد: استدعاء دالة مستوردة غير `عام` يرفضه Legacy بـ
  `E30010` بينما Arena يضمّن ويقبل؛ قائم ومقيس قبل التسجيل، وبوابة S4 تستخدم
  السطح `عام`.
- `src/stdlib/جيسون.sha` خارج `STDLIB_FILES` (ربط builtins/ABI).
- `PackageManager::build` مكتبيًا stub؛ سلطة البوابة `shahin --pkg build`.
- موضع `--arena` المدعوم هو بعد `--pkg build|test` لا قبل `--pkg`.
- `\u0000` مرفوض fail-closed (نص منتهٍ بـNUL) و`-0` عدد صحيح 0؛
  `جيسون_احصل_عدد` للعشري يعيد `int_val`.
- كاشف التسريب غير مُفعَّل في الملفات التنفيذية المولَّدة؛ لا ادعاء توازن كومة شامل.
- الإغلاق توثيق/قياس لتنفيذ S4 الموجود مسبقًا في الشجرة مع تسجيل مسبق مجمّد للعقد
  والعيوب والضوابط والطفرات قبل أي تعديل إنتاجي من هذا العمل.
- لا `VERIFY_OK` للشجرة الحية؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة فقط.
  لم يُنفَّذ `commit` ولا `push`.

## التجميد

- **المجمّد:** `%TEMP%\shahin_snap_live13_20261223` · **البيان:** `%TEMP%\snap_live13_hashes.txt`
- **التحقق:** `expected=575 snapshot=575 live=575`، `diff_count=0` (0 نقص، 0 زيادة، 0 اختلاف في `.rs`).
- **الاستثناءات:** `.git`، `target`، toolchains (`clang+llvm-...`، `w64devkit`)، `dummy_libs`، `Lang`، `test-tmp` (نفس أداة التجميد).
- البيان يلتقط الشجرة الحية وقت التجميد بما فيها تعديلات الوكلاء المتزامنين على ملفات اختبار وKPI (لم يمسّها عمل S4).
- `VERIFY_OK` للنسخة المجمّدة المعتمدة فقط؛ لا `commit`/`push` من هذا العمل.

## الملفات

- `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` (التسجيل المسبق المجمّد)
- `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON.md` …
  `AO-P2-S4-JSON-PKG-DEFECT-05-PKG-TRAILING-ARGS-IGNORED.md`
- `docs/compiler/RESULTS_P2_S4_JSON_PKG.md`
- `tools/mutations/p2-s4-json-pkg-2026-12-23.json`
- `tests/p2_s4_json_pkg_controls.rs`
- `src/qamar/runtime.c` و`src/package_manager.rs` و`src/main.rs` (الإصلاح)
- `TODO.md` و`docs/MASTER_EXECUTION_PLAN.md` و`docs/compiler/STATUS.md` (تحديث الحالة)
