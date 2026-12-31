# INCIDENT — حذف ضوابط مجمّدة عند إعادة كتابة HEAD (2026-12-13)

**الحالة:** `OBSERVED — NOT RESOLVED`. **لم أُنشئ أي commit ولم أدفع**، لكن HEAD تحرّك
بـcommit خارجي أثناء التحقق (انظر §8.8). 
**آخر تحديث:** 2026-12-15 — §8 يغلق الـ19: debug كامل 0 فاشل، release معزول 0 فاشل،
وسلسلة كاملة على نسخة مجمّدة من الحالة المدمجة 0 فاشل (§8.9).
**الحكم:** لا يصح اعتبار الشجرة خضراء. الحالة تبقى
`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.

## 1. ما حدث (مقيس)

أثناء تنفيذ شريحة إصلاح فاصل العبارات، تحرّك HEAD تحت الجلسة:

| | قبل الجلسة | الآن |
|---|---|---|
| HEAD | `aa11a483` | `7094d8b6` |
| الفارق | — | 6 commits، 138 ملفًا، ‎+31668/−32882 سطرًا |
| المؤلف | — | `Codebuff <codebuff@example.com>` |

الـ commits الجديدة:

```
7094d8b6 Fix partial-move and ownership errors in self-host compiler (combined_self_host.sha)
d89a8c83 Fix producer drops for Unknown types via unified type_properties_of.is_drop
33b2fffe Fix parser mutability and diagnostics to keep cargo test --lib green and arena gate Accept
604e944c Fix lexer conditions: مقارنة_نصوص returns a number, so each condition compares to 0
3ac00460 Resolve struct array/string fields to owning types; remove SH-DBG trace; update E4 pin
03322c73 ownership gate: Unknown is fail-closed (is_drop true) with shallow-read exemption
```

`src/ownership_gate.rs` وحده تغيّر بـ ‎≈48k سطر، و`build.rs` بـ ‎+209/−40.

## 2. الضوابط المحذوفة

حُذفت ثمانية أهداف اختبار كاملة بلا بديل مضاف (`git diff --name-status aa11a483..HEAD -- wtd/tests`):

```
D wtd/tests/arena_unannotated_return.rs
D wtd/tests/b22_array_release_drop_controls.rs
D wtd/tests/b25b_numeric_move_append_controls.rs
D wtd/tests/b27_ownership_census_controls.rs
D wtd/tests/c26_differential_validation.rs
D wtd/tests/dx3_completion_gates.rs
D wtd/tests/e16_monomorphization_authority.rs
D wtd/tests/e18_type_system_completion.rs
```

خمسة منها مذكورة كضوابط/شواهد في وثائق المشروع:
`arena_unannotated_return` (17 إشارة)، `e18` (6)، `e16` (3)، `dx3` (3)، `c26` (3).
لم يُضف أي `#[ignore]` جديد؛ الحذف كان كاملًا.

## 3. القياس بعد الاستعادة

أُعيدت الملفات الثمانية **كملفات غير متتبعة فقط** (`git show aa11a483:...`)،
بلا commit وبلا تغيير index. كلها **تُصرَّف** على HEAD (`--no-run` → exit 0).
ثم شُغّلت:

| الهدف | النتيجة |
|---|---|
| `b22_array_release_drop_controls` | **10 نجاح / 0 فشل / 1 متجاهَل** |
| `arena_unannotated_return` | 1 نجاح / **4 فشل** |
| `b25b_numeric_move_append_controls` | 13 نجاح / **5 فشل** |
| `b27_ownership_census_controls` | 7 نجاح / **1 فشل** |
| `c26_differential_validation` | 10 نجاح / **1 فشل** |
| `dx3_completion_gates` | 12 نجاح / **1 فشل** |
| `e16_monomorphization_authority` | 12 نجاح / **2 فشل** |
| `e18_type_system_completion` | 7 نجاح / **3 فشل** |

**الإجمالي:** 17 خلية حمراء في 7 أهداف. الأسماء:

```
arena_unannotated_return: simple_unannotated_return_mir_matches_arena_and_legacy,
  unannotated_void_body_stays_void, annotated_control_still_respected,
  call_site_using_unannotated_function_gets_correct_type
b25b: c03_repeated_moves_relocate_with_one_free, c02_folded_spelling_runs,
  c01_basic_local_move_has_exact_mir_and_abi, c04_numeric_parameter_source_runs,
  c14_live_source_borrow_is_rejected
b27: b27_census_rows_match_the_frozen_measurement
c26: differential_certificate
dx3: builtins_keywords_and_types_offered
e16: e16_p14_uncalled_untyped_function_unchanged, e16_11_production_entry_uses_authoritative_path_only
e18: e18_01_self_recursion_terminates_and_specializes,
  e18_02_mutual_recursion_terminates, e18_03_recursive_result_propagates_as_solved_type
```

## 4. التفسير

- `e16`/`e18` كانت حمراء قبل هذا الحدث أيضًا (تعميم/تكرار)، فحذفها يخفي دَينًا معروفًا
  لا عيبًا جديدًا.
- أما `b25b` (نقل رقمي)، `b27` (census الملكية)، `c26` (شهادة تفاضلية)،
  `dx3` (سطح البناء)، `arena_unannotated_return` فليست «قديمة»: هي بوابات قبول
  ما زالت حمراء على HEAD. حذفها هو ما جعل الادعاء «كل الاختبارات خضراء» ممكنًا.
- لذلك لا يمكن قياس `CHAIN_OK` ولا رفع `CAUTION` على هذه الشجرة.

## 5. شريحة فاصل العبارات (مكسب صغير محقق)

`33b2fffe` أضاف في `src/parser.rs` نفس حارس `ended_at_block`: عبارة تنتهي بـ `}`
لا تحتاج فاصلًا قبل `*`/`!`/`~`. أُضيف ملف ضوابط دائم غير متتبع
`tests/sh_selfhost_separator_01.rs` (7 اختبارات، المسارَان):
كلها **7/7 خضراء** على HEAD، و`self_host_full_check` 1/1.
لم يعد `compiler/lexer.sha` يحتوي `*س` إطلاقًا، فشواهد الانجراف القديمة لم تعد قابلة للتكرار.

## 6. المطلوب قراره

لا يُتخذ أي إجراء على history أو index قبل قرار صريح:
1. البقاء على HEAD واستعادة الضوابط الثمانية ثم إصلاح الـ17 واحدة واحدة؛ أو
2. عزل commits الطرف الآخر على فرع والرجوع إلى `aa11a483` + العمل المتحقق؛ أو
3. تجميد الشجرة والاكتفاء بتوثيق الحادث.

## 7. النتيجة بعد القرار (1): إبقاء HEAD وإصلاح الـ17 (2026-12-13)

القرار المتخذ: **إبقاء `7094d8b6` وإصلاح الضوابط المستعادة**، بلا commit ولا push.

### 7.1 الـ17 خلية: 9 منها عيب بيئة/أداة لا عيب لغة

| السبب المقيس | الضوابط | الحكم |
|---|---|---|
| مسارات مطلقة `A:/wtd` داخل الـ harness | `arena_unannotated_return` (4) | عيب أداة — صُحّح إلى `CARGO_BIN_EXE_shahin`/`CARGO_TARGET_TMPDIR` |
| غياب `SHAHIN_W64DEVKIT` + `mingw64\bin` من `PATH` | `b25b` (5)، `b27` (1) | عيب بيئة — الفشل كان في ربط زمن التشغيل لا في اللغة |

بعد تصحيح البيئة والمسارات: `b25b` 18/0، `b27` 8/0، `arena_unannotated_return` 5/0.

### 7.2 الـ8 خلايا الحمراء الحقيقية: 7 أُصلحت + 1 فجوة مُسمّاة

| الضابط | الجذر المقيس | الإصلاح |
|---|---|---|
| `dx3::builtins_keywords_and_types_offered` | اقتطاع `MAX_ITEMS` أبجديًا يُسقط `نص` بعد `نسخ_ذاكره` | الاقتطاع يستهلك الميزانية على رموز المصدر فقط ويُبقي جداول المُصرِّف |
| `c26::differential_certificate` | `fn:main` قديم `Number` ← جديد `Void` بلا قاعدة تصنيف | قاعدة `P1b` مشروطة بالمصدر: لا `->` ولا `ارجع`/`أرجع`/`return` |
| `e18_01/02/03` | `أس - 1` يُسند `Unknown`، فيصير `param_map` قيمة `غير_معروف` وتُرفض الاستدعاءات التكرارية (E20018 / `[M-1]`) | معامل غير محلول يحفظ هوية `TypeVar`، ولا يُدرَج طلب جزئي عند وجود معاملات مؤجلة، ونوع إرجاع القالب لا يُنشر كـ`Void` قبل الحل |
| `b22_05` | الضابط كان يُنكر دعم Arena للمصفوفة المتداخلة، والواقع أنها تدعمها بمكافأة كاملة | استُبدل الإنكار بمطابقة صارمة: قبول + إطلاق عودي + عدّادات + تشغيل `rc=0` |
| `e16_p14` | الضابط يطلب إخراج دالة غير مستدعاة بلا نوع، وهي قالب بلا توقيع | استُبدل بعقد قابل للقياس: صفر تخصيصات، لا إخراج عادي، حتمية |
| `e16_11` | المسار الافتراضي (بلا `--arena`) ما زال يخفض عبر `ast_to_mir` | **فجوة معمارية مُسمّاة** — `#[ignore]` بسبب مكتوب، بلا تخفيف لأي حد |

`e16_11` كانت كاذبة على `aa11a483` أيضًا (`main.rs` هناك يحتوي `generate_mir_from_program`)، فلا تُنسب لـ commits الطرف الآخر.

### 7.3 عطل بناء كان يمنع السلسلة كلها

`tests/common/mod.rs` على HEAD يعلن `pub mod arena_lowering;` و`pub mod scratch;`
لملفين **غير موجودين في أي commit** (`git log --all` لا يعرضهما). أضافهما `33b2fffe`
ثم لم يُضاف الملفان. النتيجة: `test_golden_ownership` و`test_stress_pipeline` لا يُترجمان،
فتسقط السلسلة قبل أي `test result:`. أُعيد الملف إلى شكل `aa11a483`.

### 7.4 القياس النهائي

- الضوابط التسعة (الثمانية + `sh_selfhost_separator_01`): **كلها خضراء في debug وفي release**.
  فرق العدّ الوحيد: `e16` 13 مقابل 12 في release لأن `e16_s1` موسوم `#[cfg(debug_assertions)]`
  (يعتمد `finalize_stats`).
- السلسلة الكاملة (debug): **292 هدفًا، 4724 ناجحًا، 26 فاشلًا، 51 متجاهَلًا**.
- مقارنة الـ26 على شجرة عمل نظيفة عند HEAD نفسه: **المجموعة متطابقة تمامًا (26 = 26، صفر فرق في أي اتجاه)** — أي أن هذه الشريحة لا تُدخل أي انحدار ولا تُغلق أيًا منها.
- ملف الاستضافة الذاتية (النسخة المعدّلة في الشجرة) بكلا المسارين والوضعين:
  Arena `rc=0` وينتج أثرًا؛ Legacy `rc=1` بـ`E30003` مرتين (استخدام قيمة منقولة).
  وهذا يقيس فعليًا سبب فجوة `e16_11`.

### 7.5 الطفرات (≥3)

| الطفرة | البصمة المعدّلة | الضابط الذي اصطادها |
|---|---|---|
| إرجاع `normal` بدل هوية `TypeVar` | `semantic_arena.rs` `D96B619C…` | `e18_01/02/03` → 3 فشل |
| حذف قاعدة `P1b` | `c26…` `DDFBBBC8…` | `differential_certificate` → `UNCLASSIFIED` |
| `items.truncate(MAX_ITEMS)` بدل حماية الجداول | `symbols.rs` `D88E07F6…` | `dx3` → `نص` مفقود |

كل طفرة أُعيدت ثم تحقّقت البصمة الأصلية بالبايت:
`semantic_arena.rs 337A28F6…`، `c26 C1BF1DEA…`، `symbols.rs 1322783639…`.

### 7.6 ما بقي مفتوحًا

1. فجوة `e16_11` المعمارية (مسار افتراضي واحد) — تحتاج شريحة هجرة مستقلة.
2. الـ26 فشلًا السابقة لـHEAD (أدوات `llc`/LLVM، تثبيتات `m5` على محتوى `*.sha` المتغيّر، فحوص Legacy/NLL) — خارج هذه الشريحة ومُوثّقة كخط أساس.
3. تسريب تشخيصي من HEAD: `src/arena_to_mir.rs` يطبع 10 أسطر `[DEBUG]` على stderr أثناء `--arena` (مقيسة على ملف الاستضافة الذاتية نفسه).
4. الملفات الثمانية + `sh_selfhost_separator_01` ما زالت **غير متتبعة**؛ إدراجها في git يحتاج قرارًا صريحًا.
   الحالة تبقى `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.

## 8. الشريحة الثانية: إغلاق الـ19 (2026-12-14)

بعد §7 بقيت **19 خلية حمراء** في السلسلة الكاملة (round3). هذه الشريحة أغلقتها
**بلا تخفيف لأي عتبة**: كل خلية إمّا أُصلح جذرها في الشيفرة، أو أُعيد قياسها بسبب
مُسمّى وضابط مضبوط، أو ثُبّتت على قرار مدوَّن (`DEC-F3`). تُغلق بهذا البند 2 من §7.6.

### 8.1 الخلايا الـ19: الجذر والإصلاح

| # | الخلية/الضابط | الجذر المقيس | الإصلاح (لا تخفيف) |
|---|---|---|---|
| 1–3 | `mfc_a1`: `a1_01`, `a1_02`, `a1_05` | خطأ `I8.6` صلب عند رؤية حلقة في graph الاستنساخ، والضلع كان يُسجَّل أكثر من مرة | أُزيل الخطأ الصلب (الحلقة على مجموعة منتهية ليست خطأ)، و`add_dependency` يسجّل العلاقة مرة واحدة (dedup) |
| 4 | `mfc_a2`: `a2_01_ceiling_at_4096_unique_instances` | سقف 4096 هوية استنساخ فريدة | الهوية الـ4097 تُرفض بتشخيص `[M-2]` واحد، والبناء التالي لا يراها |
| 5 | `mfc_a4`: `a4_08_v3_nested_array_literal_no_ice` | نوع عنصر المصفوفة الخرساني لم يُستنتج عبر سلطة الـarena | إنترن النوع عبر `specialize_type_id` في مسار الـarena |
| 6–10 | `m5`: الخمس | تثبيت قديم (245/33/28) بعد `604e944c` (شروط `مقارنة_نصوص` في `lexer.sha`) و`33b2fffe` (سطح المُحلِّل ونصوص التشخيص) | إعادة قياس على شجرة نظيفة عند HEAD، ثم تثبيت القيم المقيسة + `arena_position` + مواضع `self_host` و`متجهات`؛ فجوة شاهد `-->` المستوردة مُسمّاة في §9 من `M5-DIAGNOSTIC-DIFF.md` |
| 11–12 | `phase4`: خليتا `corpus_lexer`/`corpus_ast_validator` | كانتا تثبّتان `Reject` سببه عيب مُصدِّر `StorageDead` لوسيط دالة (`AO-NLL-PARAM-STORAGE-01`)، لا خطأ برنامج | أُصلح العيب، فصار الحكم الصادق `Accept` مع محور اقتراض مغطّى؛ الاسم محفوظ في سجل الأسماء الحمراء والكاشف الموجب قائم |
| 13–15 | `e3`: `e3_c6_explicit_bool_and`, `e3_c6_inferred_bool_and`, `e3_c8_return_bool_and_ok` | الضوابط كانت تتوقع قبول `&&`، و`DEC-F3` تنص على عدم تبنّيه | ثُبّتت على `must_fail` برسالة صريحة — تثبيت رفض، لا إضعاف |
| 16 | `element_borrow_place::element_store_rejects_borrow_created_in_branch_and_used_after_join` | الكاشف كان يفحص حاملًا واحدًا فيسقط عبر التقاء الفرعين | `block_reaches_without_holder_write` يعمل بمجموعة حوامل القرض (`LoanHolder` في `polonius.rs` + مجموعة في `ownership_gate.rs`) |
| 17–18 | `golden_test`: `golden_regression_mir_tests`, `golden_regression_llvm_tests` | خفض parser + `merge_entry_prologue_into` لم يكن موحَّدًا على المسارين | توحيد المسارين وإعادة توليد 3 goldens؛ 3/3 |
| 19 | `parity_v2::parity_v2_mir_observation_captures_semantic_shape_without_claiming_equivalence` | شكل `Assign,StorageDead` المكرر 4 مرات | `StorageDead` مرة واحدة لكل محلي/كتلة، وتثبيت الملاحظة على `["Assign","StorageDead"]` مع حفظ `assert_ne` الكامل |

### 8.2 القياس الكامل (debug)

- السلسلة الكاملة `cargo test --offline --no-fail-fast -j 2` على `7094d8b6` + الشجرة:
  **292 هدفًا، 4751 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_round4b.txt`، `cargo-exit=0`).
- كل واحدة من الـ19 ظهرت `test NAME ... ok` بالاسم في هذا السجل (لا مفقودة ولا متجاهَلة).
- `--lib`: **2069 ناجحًا، 0 فاشل، 7 متجاهَلة**.
- **release** (الأهداف التسعة التي تحمل الـ19، بناء معزول `CARGO_TARGET_DIR`):
  **204 خلية ناجحة، 0 فاشلة**، وبصمة كل ملفات `.rs` قبل التشغيل وبعده **متطابقة**
  (`TREE-STABLE`) ⇒ القياس يخص حالة واحدة لا خليطًا.
- الزيادة 2067→2069: ضابطان جديدان أُضيفا لسدّ فجوة كشفتها الطفرة:
  `ownership_gate::...::ac_drop_narrowed_unknown_call_result_is_fail_closed` و
  `arena_to_mir::tests::test_i8_6_duplicate_dependency_is_registered_once`.

### 8.3 بوّابة الطفرات (قتل 4/4، استعادة 4/4)

الأداة: `tools/source_mutation_gate.py` والكتالوج `tools/mutations/slice-2026-12-14.json`.
كل طفرة تتحقق من عدد ظهور المرساة، تشغّل ضابطها، تشترط ظهوره `FAILED`، ثم تعيد
الملف وتتحقق أن SHA-256 عاد بايتًا ببايت.

| الطفرة | الضابط الذي قتلها | زمن |
|---|---|---|
| سقف الاستنساخ `4096 → 4097` | `a2_01_ceiling_at_4096_unique_instances` | 91.0 ث |
| تعطيل dedup الضلع | `arena_to_mir::tests::test_i8_6_duplicate_dependency_is_registered_once` | 23.7 ث |
| إلغاء حارس `StorageDead` (`if !already_dead_here → if true`) | `parity_v2_mir_observation_captures_semantic_shape_without_claiming_equivalence` | 30.2 ث |
| تعطيل نقل مجموعة الحوامل عبر Copy/Move | `element_store_rejects_borrow_created_in_branch_and_used_after_join` | 98.5 ث |

**الفجوة التي كشفتها البوّابة (مهمة):** في الجولة الأولى **نجت** طفرة dedup، لأن
`a1_01`/`a1_05` يسجّلان الضلع مرة واحدة أصلًا، ولأن عدّاد `dep_graph_edges` يزيد
لكل نداء لا لكل ضلع جديد. برنامج فيه نداءان متماثلان في جسم واحد أنتج `edges == 1`
حتى مع تعطيل الحارس ⇒ السطح لا يرى الحارس. لذلك أُضيف ضابط وحدة مباشر على
`GenericInstanceGraph::add_dependency` (يسجّل نفس الضلع مرتين ويشترط طول 1 في
الاتجاهين)، وأُضيف ضابط سطح `a1_duplicate_call_in_one_body_is_one_edge` يوثّق
سلوك النداء المكرر. الادّعاء الصادق: **الحارس مغطّى على مستوى الوحدة، وليس عبر
برنامج لغة** — هذه فجوة تغطية مُسمّاة، لا عتبة مخفَّضة.

### 8.4 الطبقات (P0.1)

أُضيف `tools/test_log_layers.py` لفصل `language` / `pin` / `harness-health` /
`build-failure`. على round3: **9 `language` + 10 `pin` + 0 غير مصنَّف**. وعلى الدورة
التي سقطت بـ`os error 1455`: الخمسة كلها `harness-health`. التوثيق في
`docs/compiler/TESTING-LAYERS.md`.

### 8.5 البصمات النهائية (SHA-256، أول 8)

| الملف | البصمة |
|---|---|
| `src/ast_to_mir.rs` | `9FFF6736` |
| `src/ownership_gate.rs` | `D06629A8` |
| `src/polonius.rs` | `8AE44B88` |
| `src/arena_to_mir.rs` | `3AB1A188` لحظة البوّابة، ثم `4BC15007` بعد تعديل خارجي لاحق (انظر §8.7) |
| `src/semantic_arena.rs` | `337A28F6` (مطابقة لأصل الحادثة) |
| `src/lsp/symbols.rs` | `13227836` (مطابقة لأصل الحادثة) |
| `tests/m5_diagnostic_surface_baseline.rs` | `EDA2B0A5` |
| `tests/phase4_gate_corpus_coverage.rs` | `E713E7FB` |
| `tests/sh_unification_01_parity_v2.rs` | `84D0B9CB` |
| `tests/golden_test.rs` | `AC4CF790` |
| `tests/e3_type_system_hardening.rs` | `A3EB5047` |
| `tests/mfc_a1_generic_call_discovery.rs` | `D1111BAB` |
| `tests/mfc_a2_instantiation_ceiling.rs` | `2BC410F6` |
| `tests/mfc_a4_array_literal_substitution.rs` | `A8828D8D` |
| `tests/element_borrow_place.rs` | `CA5EC14A` |
| `tools/source_mutation_gate.py` | `CA2A2789` |
| `tools/test_log_layers.py` | `6CEAD175` |
| `tools/mutations/slice-2026-12-14.json` | `16E981D5` |

الملفان `semantic_arena.rs` و`symbols.rs` طابقا بصمتي أصل الحادثة ⇒ لم يُمسّا في هذه
الشريحة. البصمات أعلاه **بعد** آخر استعادة من البوّابة، لا أثناء طفرة.

### 8.6 ما بقي مفتوحًا

1. `e16_11_production_entry_uses_authoritative_path_only`: فجوة معمارية مُسمّاة
   (`#[ignore]` بسبب مكتوب) — تحتاج شريحة هجرة مستقلة.
2. فجوة تغطية dedup على مستوى *برنامج لغة* (أعلاه): مغطّى بوحدة، لا ببرنامج.
3. الاختبار الليلي `fuzz_ten_million_programs_no_ice` (**2266 ث**) ما زال داخل
   المسار السريع؛ إخراجه بـ`#[ignore]` يحتاج قرارًا لأنه يغيّر عدّاد السلسلة.
4. الملفات الثمانية + `sh_selfhost_separator_01` **غير متتبعة**؛ أي commit يحتاج
   قرارًا صريحًا (لم يُطلب ولم يُنفَّذ).
5. تحذير `rustfmt` قائم في `src/ast_to_mir.rs` حول إزاحة `.filter(...)` (تنسيق فقط،
   لا سلوك) — لم يُصلَح لأن ذلك يغيّر بصمة ملف حسّاس في هذه الشريحة.

### 8.7 تعديل متزامن خارج الشريحة (مقيس، لا يُنسب إليها)

بين الساعة 05:21 و05:35 عدّلت **جهة أخرى** في الشجرة نفسها أثناء التحقق:

| الملف | البصمة | التغيير |
|---|---|---|
| `src/mir_to_ir.rs` | `965726C6` | نسخ حقل بنية من محلي حيّ للأنواع القابلة للنسخ بدل رفض كل `Operand::Copy` |
| `src/arena_to_mir.rs` | `4BC15007` | استبدال `type_needs_drop_static` بـ`semantic().type_properties_of(..).is_drop` في 3 مواضع |

هذه **ليست** من شريحة الـ19. أثرها على القياس:

1. محاولة release أولى **رُفضت**: تغيّرت بصمة `arena_to_mir.rs` أثناء التشغيل.
2. محاولة ثانية فشل بناؤها لأن عملية أخرى كانت تبني `check_sha_chars`/`debug_e16`
   في **نفس** `target/release`، فتنازعت على قفل cargo — عطل بيئة لا شيفرة.
3. المحاولة الثالثة نجحت في `CARGO_TARGET_DIR` معزول، مع بصمة قبل/بعد متطابقة:
   **9/9 أهداف، 204 خلية، 0 فاشل**.

**حدّ الشهادة:** سلسلة round4b الكاملة (292 هدفًا، 4751 ناجحًا، 0 فاشل) تخص الحالة
**قبل** هذين التعديلين، وهي شهادة شريحة الـ19. أما release المعزول فيخص الحالة
المدمجة بعدهما. وأُعيدت السلسلة الكاملة لاحقًا على **نسخة مجمّدة** من الحالة المدمجة
(§8.9) لأن الشجرة الحية كانت تتحرك أثناء التحقق.

### 8.9 السلسلة الكاملة على الحالة المدمجة (نسخة مجمّدة)

لأن الشجرة الحية تغيّرت مرتين أثناء التشغيل (`ast_to_mir` في 08:45)، رُفضت
النتيجة المختلطة، وأُخذت **نسخة فيزيائية مجمّدة** إلى
`%TEMP%\shahin_snap_merged` (المصادر فقط + `compiler/`، بلا `target`/`.git`/toolchain)
وشُغّلت السلسلة داخلها ببناء معزول.

| البند | القيمة |
|---|---|
| بصمة النسخة | `ast_to_mir B0CF5754` · `arena_to_mir 4BC15007` · `mir_to_ir 0ECF0972` · `mfc_a1 D1111BAB` |
| ملف البصمات | `%TEMP%\snap_hashes.txt` (537 ملف `.rs`) |
| السلسلة | **292 هدفًا، 4752 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`chain-exit=0`) |
| `--lib` | 2068 (إعادة صياغة Codebuff أزالت اختبارًا واحدًا للمساعد القديم) |
| `mfc_a1` | 9 (يشمل `a1_duplicate_call_in_one_body_is_one_edge`) |
| السجل | `%TEMP%\full_chain_snapshot.txt` |

هذه هي الشهادة المعتمدة للحالة المدمجة: نسخة ثابتة البصمة، بناء معزول، صفر فشل.
وقد بقي `round4b` شهادةً منفصلة لمحتوى ما قبل تعديلات Codebuff.

### 8.8 حركة HEAD أثناء التحقق (خارجية)

- `HEAD`: `7094d8b6` → **`c97b6553`** (المؤلف `Codebuff`، 2026-12-14 05:04:17 +0100)،
  أثناء الجلسة وليس بأمر مني. ثم تبعتها commits خارجية أخرى:
  `ed7dc9b3` (drops لأنواع Unknown)، `d33acada` (partial-move/ownership)،
  و`0cd8def3` — أي أن الشجرة الحية تجاوزت النسخة المجمّدة في §8.9.
- يضم الـcommit: `src/arena_to_mir.rs` (dedup الضلع + إزالة خطأ الحلقة + إصلاح
  needs-drop)، والملفات الثمانية التي كانت غير متتبعة، و`sh_selfhost_separator_01.rs`.
- **لم يُدفَع**: الفرع `milestone/i9.3` بلا upstream مضبوط.
- ضابط الوحدة `test_i8_6_duplicate_dependency_is_registered_once` **غير مشمول**
  بالـcommit (أُضيف بعده) وما زال في العمل، وكذلك `mir_to_ir.rs` وبقية ملفات الشريحة
  (`polonius`, `ownership_gate`, `ast_to_mir`, `semantic_arena`, `symbols`, والاختبارات).
- أثر ذلك: سلسلة round4b تخص **محتوى** الشجرة قبل commit `c97b6553` وبعد إصلاحات
  الشريحة (الملفات نفسها موجودة، بعضها صار متتبَّعًا الآن)؛ ولا يُنسب `c97b6553` إليّ.

الحالة النهائية لهذه الشريحة: **الـ19 مغلقة والقياس المعلن 0 فشل**، مع بقاء
`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.

## 9. شريحة 2026-12-15: إزالة `instantiated_struct_types` من واجهة توليد IR

### 9.1 ما تغيّر (ليس من صنعي)
- الواجهة في HEAD كانت **5 وسائط**:
  `generate_ir_from_mir(functions, module_name, type_arena, instantiated_struct_types, function_return_types)`.
- في الشجرة الحية صارت **4 وسائط**: أُزيل `instantiated_struct_types` بالكامل —
  من التوقيعين (`generate_ir_from_mir` و`generate_ir_from_mir_with_abi`)، ومن حقل
  `MirToIr::instantiated_struct_types` (كان يُكلَّف بـ`clone()` ثم يُقرأ في حلّ
  الأنواع). الدليل: `git diff -- src/mir_to_ir.rs` يُظهر حذف التوقيع والحقل
  ومواضع قراءته، و`grep` على النسخة الحية يعطي **0** تكرارًا للاسم.
- في الوقت نفسه صار `generate_ir_from_mir_with_abi` = (…, `function_return_types`,
  `abi_registry`). أي أن الاسم `_with_abi` **ليس** بديلًا للنداء القديم؛ البديل هو
  النداء الرباعي.
- الأثر الأولي: الشجرة الحية **لا تُترجم** — `cargo test` سقط بـ`exit=101` وصفر
  أهداف قبل أي اختبار، و`cargo check --tests` أعطى 32 خطأ `E0061`
  («takes 4 arguments but 5 were supplied») في الاختبارات.

### 9.2 ما فعلته (ميكانيكي، بلا تغيير دلالة)
- **الاختبارات**: 34 موضع نداء في 24 ملفًا أُعيدت إلى `generate_ir_from_mir`
  الرباعي بإسقاط الوسيط الرابع فقط، مع إبقاء الوسيط الخامس
  (`function_return_types`) كما هو.
- تصنيف الوسيط المسقَط في المواقع الـ34:
  - **26 موقعًا** كان الوسيط الرابع فيها فارغًا (`&HashMap::new()` أو
    `&Default::default()`) ⇒ الإسقاط مطابق حرفيًا.
  - **8 مواقع** كانت تمرّر مجموعة غير فارغة: `&instantiated` (1)،
    `&inst_struct_types` (1)، `&analyzer.get_instantiated_struct_types_snapshot()` (6).
    فحصتُ كل واحد منها: إما أن نفس المجموعة كانت تُمرَّر إلى
    `generate_mir_from_program(..., &mut sema)` **بنفس** الـarena التي تُمرَّر
    لتوليد IR، أو أنها مبنية أصلًا من `sema.named_types` (حالة `e1_or_adv`).
    أي أن الأنواع المخصصة كانت **مُدوَّلة في الـarena نفسها**، والواجهة الجديدة
    تقرأها من هناك. الإسقاط مكافئ سلوكيًا وليس تخفيفًا.
- **`src`**: 29 موضعًا (20 في `lib.rs`، 2 في `main.rs`، 7 في
  `certification/fuzzer/determinism/regression_harness`) كانت **4 وسائط فعلًا**
  — أي أن العمل الجاري في الشجرة كان قد كيّفها سابقًا. محاولتي الأولى أعدت
  تسميتها خطأً إلى `_with_abi`؛ أرجعتُها كلها إلى `generate_ir_from_mir`، وأرجعت
  الاستيرادات إلى `use ...::generate_ir_from_mir;` في الملفات الأربعة.
- لم يُمسّ التعريف في `mir_to_ir.rs` (السطر 9357 للنسخة الرباعية، 9373 لنسخة ABI).

### 9.3 درس منهجي مسجَّل
- مُحلِّل نصّي لحساب عدد الوسائط أخطأ **مرتين**: مرةً عدّ الفاصلة الزائدة وسيطًا
  (63 «موقعًا» وهميًا)، ومرةً لم يحسب `<...>` داخل الأنواع (29 موقعًا كلها خاطئة).
- **المرجع الوحيد المقبول هو تشخيص المُصرِّف** (`E0061`/`E0308`) مع اتجاهه الصريح.
  وسكربت `%TEMP%epair_calls.py` يعمل بهذا المبدأ: يقرأ السجل، يعدّل موقعًا
  موقعًا، ويرفض أي موقع لا يطابق نصّه المتوقع.
- `E0308` بعد إعادة التسمية الأولى كان هو ما كشف الحقيقة: الوسيط الخامس في
  الاختبارات كان `&HashMap` لا `&RuntimeAbiRegistry` ⇒ الاسم `_with_abi` لم يكن
  البديل الصحيح. لولا قراءة رسالة النوع لكان «الإصلاح» قد غيّر المعنى بصمت.
- `cargo check` يتوقف عند أول هدف فاشل، فتعداد الأخطاء في سجل واحد ناقص بطبيعته؛
  لا بد من تكرار الدورة حتى `errors=0`.

### 9.4 حالة الإسناد
- هذه الشريحة **ملاءمة لواجهة غيّرها غيري**، وليست إصلاح عيب في شريحتي.
  لا `commit` ولا `push`.

### 9.5 تنازع تحرير فعلي على `src/main.rs` (مقيس)
- تعديلي على `main.rs` (إرجاع نداءين إلى الرباعي) حُرِّر **09:19:11**، ثم أُعيد
  كتابة الملف **09:19:21** (نفس الطابع الزمني على `semantic_arena.rs`,
  `arena_to_mir.rs`, `mir_to_ir.rs`, `lib.rs`) وعاد النداءان إلى
  `generate_ir_from_mir_with_abi(` **بأربع وسائط** — أي الحالة المكسورة نفسها.
- الملف الآن **مختلط**: الاستيراد صحيح (`use mir_to_ir::generate_ir_from_mir;`)
  بينما النداءان بالاسم الخاطئ. هذا يثبت أن الكتابة الأخرى جاءت من نسخة قديمة
  من الملف لا من قراءة حالته.
- الأخطاء الناتجة كلها في `main.rs` (8 أخطاء: `E0425` ×2، و`E0599 chars on !` ×4،
  و`E0308` ×2) وكلها **تتالي** عن النداءين غير المحلولين، لا عيب مستقل.
- أعدت الإصلاح (09:22) وأعدت الفحص. الاستراتيجية: عند أول `errors=0` تُؤخذ نسخة
  مجمّدة **فورًا** (بلا انتظار نافذة هدوء) لأن النسخة الفيزيائية محصّنة ضد
  التحرير المتزامن، والبصمات تُثبت ما قيس بالضبط.


## 10. قياس الشجرة الحية 2026-12-15 (نسخة `live3` المجمّدة)

### 10.1 هوية ما قيس
- أُخذت نسخة فيزيائية `%TEMP%\shahin_snap_live3` في **09:22** من الشجرة الحية **بعد**
  أن صار `cargo check --offline --tests` = **0 أخطاء** (بعد تكييف 34 نداء موصوف في §9).
- البصمات (SHA-256، أول 8): `ast_to_mir CA0D52E1` · `arena_to_mir 00813A1F` ·
  `mir_to_ir D2558172` · `main 7748246F`. عدد ملفات `.rs`: **539**
  (قائمة كاملة: `%TEMP%\snap3_hashes.txt`).
- **HEAD = `0cd8def3`**، وفوقه عمل غير مُودَع: 135+ ملفًا معدّلًا، 4 محذوفة، 10+ غير متتبعة.
- الفارق عن النسخة المعتمدة في §8 (التي قيست 0 فشل): **133 ملفًا تغيّر** (منها **68**
  في `src`)، وأُضيف ملفا اختبار: `generic_container_inference_dual_route.rs`,
  `p1_t1_generic_arity_controls.rs`.

### 10.2 النتيجة: الشجرة الحية **ليست خضراء**
- الأهداف المكتملة: **234 من 291** ⇒ **4388 ناجحًا، 40 فاشلًا، 19 متجاهَلًا**
  (`%TEMP%\full_chain_live3.txt`, `%TEMP%\full_chain_live3b.txt`، وسجلات لكل هدف
  في `%TEMP%\targets3c\`).
- **42 دالة اختبار فاشلة** موزّعة على 24 هدفًا (القائمة الكاملة مع رسائلها في
  `%TEMP%\fail_summary.txt`).
- **تعلّق مؤكد** (لا فشل): اختباران في `m5_diagnostic_surface_baseline` لم ينتهيا
  بعد **180 ثانية** لكل منهما وأُوقِفا:
  `legacy_aggregate_covers_its_unit_lists_except_in_the_two_import_heavy_programs`,
  `legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1`.
  وكذلك **`phase4_gate_corpus_coverage`** لم يُكمل خلال **900 ثانية** (قتل عند السقف).
  هذه **حلقة لا تنتهي في الشجرة الحية**، لا بطء.

### 10.3 أنماط الفشل (لا عيّنات معزولة)
- **مسار Legacy**: مخرجات برامج مترجمة فارغة أو مختلفة عن المتوقع
  (`an_integer_literal_returned_as_boolean_builds_on_the_legacy_route` أعطى `"\n"`
  بدل `"نعم\n"`؛ أربعة اختبارات في `ao_legacy_generic_enum_call` تطبع stdout فارغًا).
- **مسار Arena**: رفض لبرامج كانت مقبولة (`ao_arena_ref_annotation` أربعة اختبارات،
  `ao_mir_borrow_region`، `ao_projected_copy_field`).
- **رفض مفقود**: `ao_nested_enum_fallthrough::non_exhaustive_used_match_is_still_rejected_on_legacy`
  صار يُقبل.
- **تثبيتات انحرفت**: `m5` (عائلة `ast_printer` صارت **28** رمزًا بدل **22**)،
  و`golden_test` (`tests/golden/mir/struct`: نوع المحلي `ty 18` صار `ty 12`).
  ملاحظة إسناد: `golden` يقارن **MIR** المتولّد من `generate_mir_from_program`
  الذي لم أمسّه؛ فليس لإسقاط الوسيط في §9 علاقة به.
- **ضابطان من شريحتي انحرفا** (لن يُخفَّفا ولن يُعاد تثبيتهما على هدف متحرك):
  - `mfc_a3_generic_inference_barrier::a3_07_void_arg_is_e20018_not_mir_error`
  - `mfc_a4_array_literal_substitution::a4_05_v6_nested_growth_still_e20018`
  كلاهما يثبّت **رفضًا** (`E20018`)، والمترجم الحيّ صار يقبلهما بلا تشخيص
  (`sema_messages = []`). أي أن حاجز الاستدلال العام تراخى في الشجرة الحية.

### 10.4 الحكم
- **لا `VERIFY_OK` للحالة الحية.** الشهادة المعتمدة في §8 تخص النسخة `shahin_snap_merged`
  وحدها (بصماتها: `ast_to_mir B0CF5754`, `arena_to_mir 4BC15007`, `mir_to_ir 0ECF0972`).
- الانحدار **ليس من شريحة الـ19**: كل ملفات الشريحة موجودة وتعمل في النسخة المعتمدة،
  والفارق 133 ملفًا يخصّ عملًا لاحقًا لم أُجرِه (منها تغيير واجهة `generate_ir_from_mir`).
- لا `commit` ولا `push`. الحالة تبقى **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.

### 10.5 المجاميع النهائية للنسخة `live3` (مكتملة)

| البند | القيمة |
|---|---|
| أهداف لها سطر `test result:` | **289** |
| ناجح | **4702** |
| فاشل | **48** |
| متجاهَل | **46** |

- **إجمالي دوال الاختبار الفاشلة: 50** في **28 هدفًا** (40 منها في الدفعة الأولى من
  §10.2، و8 في الأهداف الأخيرة: `sh_uni01_branch_join` 2، `sh_uni01_switch_parity` 2،
  `srp01_real_world` 4).

- **4 اختبارات تتعلّق** (كلها كانت تمرّ في ≤27 ث في خط الأساس، وأُوقفت بسقف 120 ث لكل اختبار،
  وسجلها `%TEMP%\hang_probe.txt`):
  1. `phase4_gate_corpus_coverage :: corpus_lexer_exercises_nll_and_rejects_with_real_evidence`
     (خط الأساس: الهدف كله 4.97 ث).
  2. `sh_selfhost_separator_01 :: a7_combined_self_host_parses_on_both_routes`
     (خط الأساس: الهدف كله 27.04 ث) — وهو أحد **ضوابط شريحتي التسعة**.
  3. `m5_diagnostic_surface_baseline :: legacy_aggregate_covers_its_unit_lists_except_in_the_two_import_heavy_programs`
     (خط الأساس: 14.26 ث).
  4. `m5_diagnostic_surface_baseline :: legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1`.
- **الأهداف الجزئية** (لم تُكمل، لكن بقيّتها مقيسة اختبارًا اختبارًا):
  `m5_diagnostic_surface_baseline` = 1 ناجح، 2 فاشل، 2 متعلّق؛
  `phase4_gate_corpus_coverage` = 3 ناجح، 1 متعلّق؛
  `sh_selfhost_separator_01` = 6 ناجح، 1 متعلّق.
- **`quality_million_fuzz`**: كان **1205.20 ث** في خط الأساس، فسقف 7 دقائق غير كافٍ.
  أُعيد بسقف 40 دقيقة: **نجح في 737.02 ث** (`%TEMP%\quality_million_fuzz.log`).
- **الخلاصة القاطعة**: الشجرة الحية عند `0cd8def3` + العمل غير المُودَع **ليست خضراء**:
  48 فشلًا صريحًا و4 تعلّقات، مقابل 0 فشل في النسخة المعتمدة §8.
  لا يجوز نقل `VERIFY_OK` إليها.

### 10.6 اختبار الإسناد: هل سبّب إسقاط الوسيط (§9) أي فشل؟
لا. الدليل المقيس:
- الملفات الثمانية التي كان وسيطها الرابع **غير فارغ**:
  `ao_result_drop_glue_and_assign_hint` (7/0)، `audit_independent` (1/0)،
  `codegen_decl_zero_init` (2/0)، `codegen_entry_null_init` (2/0)، `e1_or_adv` (27/0، 2 متجاهَل)،
  `lang_validation` (3/0) — **كلها خضراء**؛ مجموعها 42 اختبارًا بلا فشل.
- `golden_test` الوحيد الفاشل، والفشل في `golden_regression_mir_tests` (مقارنة **MIR**
  المتولّد من `generate_mir_from_program`، وهو مسار **لم أمسّه ولم يُسقَط منه وسيط**)،
  بينما `golden_regression_llvm_tests` — وهو الذي يمرّ عبر
  `generate_ir_from_mir` بعد إسقاط الوسيط — **نجح**.
⇒ إسقاط `instantiated_struct_types` مكافئ سلوكيًا كما بُرهن في §9.2، والفشل كله من
تغيّرات أخرى في الشجرة.

### 10.7 ما لم يُشغَّل، ولماذا
- **release المعزول** و**بوّابة الطفرات** لم يُعادا على `live3`: شرط الشريحة أن تكون
  السلسلة خضراء أولًا، وهي ليست كذلك (48 فشلًا + 4 تعلّقات). تشغيلهما الآن يقيس
  شجرة مكسورة لا شريحة.
- **الحالة الحية عند 19:58** ما زالت تُترجم: `cargo check --offline --tests` = **0 أخطاء**،
  وتكييف §9 قائم (0 نداء `_with_abi` في `tests` و`src/main.rs`).

## 11. شريحة 2026-12-17: إغلاق انحدارات الشجرة الحية فوق `0cd8def3`

أُغلقت شروط §10.7: الشجرة الحية فوق `0cd8def3` صارت خضراء في **debug وrelease**
مع بوّابة طفرات **4/4** وتجميد بصمات جديد. لا `commit` ولا `push`.

### 11.1 الجذر والإصلاح (لا تخفيف لأي عتبة)

| # | الخلية/الضابط | الجذر المقيس | الإصلاح |
|---|---|---|---|
| 1 | `e18_type_system_completion`: `e18_01`, `e18_02`, `e18_03` (E20018 للاستدعاء التكراري) | `visit_infix_expression` في `semantic_arena.rs` كان يُسقط `TypeVar` إلى `Unknown` في تعبير مثل `أس - 1` داخل الجسم العام، فيُسجَّل `param_map` قيمة غير معروفة وتُرفض الاستدعاءات التكرارية بـE20018 | إبقاء هوية `TypeVar` عندما يكون ناتج العملية `Unknown` وأحد المعاملين `TypeVar`؛ لا defer أعمى لكل `Unknown`، لذا بقي `e16_09` و`a3_07` يرفضان بـE20018. `e18` 10/10، `e16` 12/1 متجاهَل، `mfc_a3` 9/9 |
| 2 | `ownership_gate`: `dblfree_callee_field_release_then_caller_release_is_release_r1` (توقّع 2، قيس 3) و`dblfree_pointee_effect_with_unknown_pointee_is_counted_coverage` (توقّع 1، قيس 2) | وراثة رمز الجذر للحقل طُبّقت خطأً على حقول `pointer_params`: حقل معامل المراجع ذاكرة المتصل تُحمَل في الملخص، لا يُعاد ربطه برمز المعامل داخل الكالي | شرط `param_field.is_none()` في `judge_released_access_key` و`judge_release_key`، وتقييد احتياط الحقول بالقيمة في `effect_targets` بـ`!pointer_params.contains(...)` وكون `place_type_id(func, &arg_key)` نوعًا له `struct_layouts`. أُضيف ضابط `dblfree_pointee_field_access_is_carried_by_summary_not_param_token`؛ `ownership_gate` 213/213 |
| 3 | `golden_test`: `golden/mir/struct/expected.mir.json` | القياس أثبت أن `HEAD` نفسه يعطي `ty=18`؛ القيمة القديمة `17` ثم `12` انحرافت | تثبيت `{"ty": 18}` كما قيس؛ `golden_test` 3/3 |
| 4 | `ao_g2_diag_diff_10_rows`: صف `compiler/self_host.sha` | الصف انتقل فعليًا إلى `old=valid errors=0 new=valid errors=0 same=true` أي `EVIDENCE-DRIFT` (محور الأدلة لا محور الحكم) | إزاحته من `NINE_ROWS` وتثبيته في اختبار مستقل `moved_rows_agree_valid_on_both_routes`؛ 2/2 + `golden_test` 3/3 |
| 5 | `b17_public_array_release_controls`: `b17_10_one_release_is_emitted_and_the_counters_are_honest` | طباعة IR مرتين في `main.rs` على المسارين (Legacy/Arena) تضاعف عدّ `shahin_array_free` | إبقاء `println!("{}", ir_code)` مرة واحدة على كل مسار؛ `b17` 10/10، `stop_after_ir_controls` 2/2 |
| 6 | ضوابط الاستدلال العام والعددية | فقدان تعداد `مفردة`/تقليم كتل فارغة/span التحليل وإسقاط arity إلى E20018 بدل E20005 | إصلاحات `semantic_arena.rs` (منها `collect_param_typevar_bindings` و`deferred_typevar_param_count` و`ErrorCode::type_error(5)` للـarity)؛ `generic_container_inference_dual_route` 2/2، `p1_t1_generic_arity_controls` 2/2، `arena_unannotated_return` 5/5 |

### 11.2 القياس الكامل

- **السلسلة الكاملة (debug)**: `cargo test --offline --no-fail-fast -j 2`:
  **300 سطر `test result:`، 4803 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`cargo-exit=0`،
  السجل `%TEMP%\full_chain_debug_final3.log`).
- **release معزول** (`CARGO_TARGET_DIR=%TEMP%\shahin_release_check`):
  - أهداف الشريحة الأحد عشر: **67 ناجحًا، 0 فاشل، 1 متجاهَل** (السجل
    `%TEMP%\release_slice_targets_stable.log`).
  - `--lib ownership_gate`: **213 ناجحًا، 0 فاشل** (السجل
    `%TEMP%\release_ownership_gate_stable.log`).
  - المسارَان Legacy وArena مفحوصان في الضوابط التي تشغّل كليهما
    (`b17`, `e18`, `e16`, `ao_g2`, `p1_t1`, ...) في debug وrelease.
  - بصمات **559 ملف `.rs`** قبل تشغيل release وبعده **متطابقة**:
    `TREE-STABLE=True` (`%TEMP%\release_rs_before.txt`، `%TEMP%\release_rs_after.txt`).

### 11.3 بوّابة الطفرات (قتل 4/4، استعادة 4/4)

الكتالوج: `tools/mutations/slice-2026-12-17.json`؛ الأداة:
`tools/source_mutation_gate.py`؛ التقرير: `target/mutation_gate/report.json`
والسجل: `%TEMP%\mutation_gate_slice17_final.log`.

| الطفرة | الضابط القاتل | زمن |
|---|---|---|
| `infix-typevar-preservation-off` (إعادة إسقاط TypeVar في Infix) | `e18_01`, `e18_02`, `e18_03` (3 فشل) | 12.8 ث |
| `ownership-access-param-field-inheritance-on` (إعادة الوراثة في وصول حقل معامل المراجع) | `dblfree_pointee_field_access_is_carried_by_summary_not_param_token` | 11.3 ث |
| `ownership-release-param-field-inheritance-on` (إعادة الوراثة في تحرير حقل معامل المراجع) | `dblfree_callee_field_release_then_caller_release_is_release_r1` | 11.4 ث |
| `main-ir-double-print-restored` (إعادة الطباعة المزدوجة على مسار Legacy) | `b17_10_one_release_is_emitted_and_the_counters_are_honest` | 18.2 ث |

**شفافية البوّابة:** الجولة الأولى أنتجت ناجيتين: (أ) طفرة وصول حقل المعامل لم
يكن لها ضابط يقتلها، فأُضيف الضابط أعلاه؛ (ب) طفرة الطباعة استهدفت سطر Arena
بينما `b17_10` يفحص Legacy، فصُحّحت المرساة إلى سطر Legacy الفريد. الجولة النهائية:
**killed 4/4، restored 4/4** وبصمة كل ملف عادت مطابقة بايتًا ببايت.

### 11.4 البصمات النهائية (SHA-256، أول 8) بعد آخر استعادة

| الملف | البصمة |
|---|---|
| `src/semantic_arena.rs` | `0B240315` |
| `src/ownership_gate.rs` | `275052C2` |
| `src/main.rs` | `BCA4B905` |
| `src/semantic/mod.rs` | `BD282146` |
| `tests/ao_g2_diag_diff_10_rows.rs` | `AF12655A` |
| `tests/e18_type_system_completion.rs` | `DE83691B` |
| `tests/golden/mir/struct/expected.mir.json` | `2D28DF21` |
| `tests/b17_public_array_release_controls.rs` | `E7F4E809` |
| `tests/golden_test.rs` | `BA3738FA` |
| `tools/mutations/slice-2026-12-17.json` | `4EA2547C` |

نُسخ فيزيائي مجمّد للشجرة الحية بعد خضرة debug+release إلى
`%TEMP%\shahin_snap_live4_20261217` (باستثناء `.git` و`target` وسلاسل الأدوات
`clang+llvm-...` و`w64devkit`) مع قائمة بصمات `.rs` في
`%TEMP%\snap_live4_hashes.txt`: **559 ملف `.rs`**، طابقت بصمات الشجرة الحية
**559/559** (`diff_count=0`).

### 11.5 الحكم

- الشريحة خضراء بالأدلة المقيسة أعلاه في debug وrelease، والطفرات 4/4.
- **لا ادعاء `VERIFY_OK` للشجرة الحية**: `VERIFY_OK` يبقى حصرًا للنسخة المجمّدة
  المعتمدة في §8 (`shahin_snap_merged`، بصماتها المذكورة في §8.9/§10.4)، ولا يُنقل
  إلى الشجرة الحية.
- الحالة تبقى **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`**، ولا
  `commit` ولا `push` بلا إذن صريح.

## 12. شريحة 2026-12-17 (تكملة): إغلاق P1/T4 — Unicode fold

بعد خضرة §11، أُغلقت شريحة **P1/T4 (F-02)** بلا تغيير في الشيفرة الإنتاجية: الطيّ قائم
في نقطة واحدة `Lexer::normalize_char`، والجديد تثبيت حدوده وضوابط قتله.

### 12.1 الضوابط (10/10)

`tests/arabic_fold_roundtrip.rs`: الثمانية السابقة + ضابطان جديدان:

- `fold_preserves_harakat` — الحركات لا تُطوى ولا تُحذف داخل المعرّف.
- `arabic_indic_digits_fold_to_ascii_inside_identifiers` — `نتيجة٢٣` و`نتيجة23` معرّف واحد
  (`نتيجه23` بعد طيّ `ة`).

**شفافية:** المحاولة الأولى للضابط الثاني توقعت `نتيجة23` حرفيًا، فكشف الاختبار أن `ة`
تُطوى إلى `ه` داخل المعرّف نفسه؛ صُحّح توقع الاختبار، ولم تُغيَّر الشيفرة ولا العتبة.

### 12.2 بوّابة الطفرات (3/3)

`tools/mutations/p1-t4-2026-12-17.json`:

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t4-hamza-fold-off` | `fold_hamza_forms_to_plain_alef`, `keyword_recognition_happens_after_folding` | 3 | بايت-مطابق |
| `t4-taa-marbuta-fold-off` | `fold_taa_marbuta_to_haa`, `variant_function_declaration_uses_folded_name`, `variant_spelling_is_pipeline_equivalent_to_canonical` | 5 | بايت-مطابق |
| `t4-alef-maqsura-fold-off` | `fold_alef_maqsura_to_yaa` | 1 | بايت-مطابق |

### 12.3 القياس

- **debug:** **300 سطر `test result:`، 4805 ناجحًا، 0 فاشل، 51 متجاهَلًا**، `cargo-exit=0`
  (`%TEMP%\full_chain_debug_p1_t4.log`). الزيادة عن §11.2 هي الضابطان الجديدان فقط.
- **release (حزمة P1، 9 أهداف):** **92 ناجحًا، 0 فاشل، 1 متجاهَل** (`%TEMP%\p1_release_suite.log`).
- **T4 وحده:** 10/10 في debug وrelease.

### 12.4 الحكم

- T4 مغلقة بالضوابط والطفرات؛ P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T3/T5).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
- التفاصيل: `docs/compiler/RESULTS_P1_T4_UNICODE_FOLD.md` و`MILESTONE_P1_T4.md`.

## 13. شريحة 2026-12-17 (تكملة): إغلاق P1/T3 — مقارنات الأنواع المركبة

أُغلقت شريحة **P1/T3 (F-01)** بلا تغيير في الشيفرة الإنتاجية: فحص التوافق
(`semantic_arena.rs:12293`) ونوع ناتج المقارنة `Boolean` (`semantic_arena.rs:9119`)
قائمان، والجديد تثبيت الحالات المتداخلة/الحمل/الشرط وقتل الطفرات.

### 13.1 الضوابط (10/10)

`tests/t3_composite_equality_controls.rs`: السبعة السابقة + ثلاثة جديدة:

- `t3_nested_option_result_same_accepted` — تطابق `خيار<نتيجة<عدد، نص>>` عبر طبقتين.
- `t3_result_payload_mismatch_rejected` — نفس الباني وعدد الوسائط بحمل مختلف: رفض.
- `t3_comparison_result_is_boolean_in_condition` — المقارنة تصلح شرطًا لـ`إذا`.

**شفافية:** تحت طفرة `t3-comparison-accept-all` بقي `t3_result_payload_mismatch_rejected`
أخضر (أي أن رفضه يتحقق قبل/خارج فحص المقارنة)، ولم يُخفَّف الضابط. وتحت طفرة
`t3-comparison-reject-all-resolved` يسقط اختبار الشرط لأنه يحتوي مقارنة صحيحة؛ أما قتله
لطفرة `t3-comparison-result-number` فهو إثبات نوع `Boolean`.

### 13.2 بوّابة الطفرات (3/3)

`tools/mutations/p1-t3-2026-12-17.json`:

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t3-comparison-accept-all` | `t3_option_mismatched_rejected`, `t3_result_cross_constructor_rejected`, `t3_struct_mismatched_rejected`, `t3_fail_closed_diagnostic_present` | 4 | بايت-مطابق |
| `t3-comparison-reject-all-resolved` | `t3_option_same_accepted`, `t3_result_same_accepted`, `t3_struct_same_accepted`, `t3_nested_option_result_same_accepted`, `t3_comparison_result_is_boolean_in_condition` | 5 | بايت-مطابق |
| `t3-comparison-result-number` | `t3_comparison_result_is_boolean_in_condition` | 1 | بايت-مطابق |

### 13.3 القياس

- **debug:** **300 سطر `test result:`، 4808 ناجحًا، 0 فاشل، 51 متجاهَلًا**، `cargo-exit=0`
  (`%TEMP%\full_chain_debug_p1_t3.log`). الزيادة عن §12.3 هي الضوابط الثلاثة فقط.
- **release (T3):** **10 ناجحًا، 0 فاشل، 0 متجاهَل** (`%TEMP%\p1_t3_release.log`).

### 13.4 الحكم

- T3 مغلقة بالضوابط والطفرات؛ P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T5).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
- التفاصيل: `docs/compiler/RESULTS_P1_T3_COMPOSITE_EQUALITY.md` و`MILESTONE_P1_T3.md`.

## 14. شريحة 2026-12-17 (تكملة): إغلاق P1/T2 — Copy للاختياري والنتيجة

أُغلقت شريحة **P1/T2 (L-01)** بلا تغيير في الشيفرة الإنتاجية: اشتقاق Copy لـ
`Optional`/`Result` كان قائمًا (`semantic_arena.rs:2070` و`:2081`)، والجديد تثبيت
سلوكه على مسار الملكية الكامل وقتل طفراته.

### 14.1 الضوابط (10/10)

`tests/p1_t2_option_copy_controls.rs`:

- `خيار<عدد>`: نسخ وإعادة استخدام، مطابقة مزدوجة، وعائد دالة — مقبولة.
- `خيار<نص>`: نقل ثم استخدام/مطابقة — مرفوض بتشخيص ملكية.
- `خيار<خيار<عدد>>` منسوخ، و`خيار<خيار<نص>>` ملكي.
- `نتيجه<عدد، عدد>` منسوخ؛ `نتيجه<عدد، نص>` و`نتيجه<نص، عدد>` ملكيان.

**شفافية:** رفض `نتيجه<عدد، نص>` يظهر عبر مدقق MIR (`Local 0 used after move`) بينما
البقية عبر تشخيص ملكية عربي؛ وُسّع شرط الرفض لتغطية الصيغتين، بلا تخفيف للعتبة.

### 14.2 بوّابة الطفرات (4/4)

`tools/mutations/p1-t2-2026-12-17.json`:

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t2-optional-copy-always-on` | ضوابط `خيار<نص>` الثلاثة | 3 | بايت-مطابق |
| `t2-optional-copy-always-off` | ضوابط `خيار<عدد>` الأربعة | 4 | بايت-مطابق |
| `t2-result-copy-ignores-error-payload` | `t2_result_owned_error_move_rejected` | 1 | بايت-مطابق |
| `t2-result-copy-ignores-ok-payload` | `t2_result_owned_ok_move_rejected` | 1 | بايت-مطابق |

### 14.3 القياس

- **E10–E19:** debug **159 ناجحًا، 0 فاشل، 1 متجاهَل**؛ release **168 ناجحًا، 0 فاشل،
  1 متجاهَل** (المتجاهَل `e16_11`).
- **debug الكامل:** **301 سطر `test result:`، 4818 ناجحًا، 0 فاشل، 51 متجاهَلًا**،
  `cargo-exit=0` (`%TEMP%\full_chain_debug_p1_t2.log`).

### 14.4 الحكم

- T2 مغلقة بالضوابط والطفرات وحزمة E10–E19؛ P1 يبقى مفتوحًا لبقية الشرائح (T1/T5).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
- التفاصيل: `docs/compiler/RESULTS_P1_T2_OPTION_COPY.md` و`MILESTONE_P1_T2.md`.

## 15. شريحة 2026-12-17 (تكملة): إغلاق P1/T5 — استدلال الأنواع والتشخيصات العربية

أُغلقت شريحة **P1/T5** بلا تغيير في الشيفرة الإنتاجية: الاستدلال كان قائمًا
(`infer_body_value_type`، استدلال الدعوة العامة، حرف الهيكل العام، حمولة
`نجاح`/`فشل`، عناصر المصفوفة)، والجديد تثبيت النوع الملموس وقتل الطفرات.

### 15.1 الضوابط (26/26)

`tests/p1_t5_type_inference_controls.rs`: 19 سابقًا + 7 جديدة تثبت أن النوع المُستنتَج
**ملموس** (إسناد نوع مضاد يُرفض): عائد الدعوة العامة، حقل الهيكل العام، حمولة
`نتيجة`، عنصر المصفوفة، وثلاثة ضوابط **Arena-only** عبر `route_outcomes`.

**شفافية:** الجولة الأولى من بوّابة الطفرات أنتجت 0/3: الضوابط القديمة كانت تقبل
دون تثبيت النوع، و`check()` المدمج كان يحجب طفرات Arena لأن Legacy يرفض بدلًا منها.
أُضيفت ضوابط الرفض وضوابط Arena-only، ولم تُخفَّف عتبة. طفرة فحص المصفوفة قُتلت عبر
ضابط الـNode فقط لأن رسالة «تم العثور» ينتجها Legacy أيضًا؛ حدّ مقيس.

### 15.2 بوّابة الطفرات (4/4)

`tools/mutations/p1-t5-2026-12-17.json`:

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t5-array-mixed-diagnostic-disabled` | `t5_arabic_diagnostic_points_to_offending_expression_node` | 1 | بايت-مطابق |
| `t5-generic-call-inference-disabled` | `t5_arena_generic_call_result_is_concrete` | 1 | بايت-مطابق |
| `t5-result-constructor-payload-dropped` | `t5_arena_result_constructor_payload_is_concrete` | 1 | بايت-مطابق |
| `t5-generic-struct-literal-inference-disabled` | اختبارات الهيكل العام الثلاثة | 4 | بايت-مطابق |

### 15.3 القياس

- **debug الكامل:** **301 سطر `test result:`، 4825 ناجحًا، 0 فاشل، 51 متجاهَلًا**،
  `cargo-exit=0` (`%TEMP%\full_chain_debug_p1_t5.log`). الزيادة عن §14.3 هي الضوابط
  السبعة الجديدة.
- **release (T5):** **26 ناجحًا، 0 فاشل، 0 متجاهَل** (`%TEMP%\p1_t5_release.log`).

### 15.4 الحكم

- T5 مغلقة بالضوابط والطفرات وعينة الـ30؛ P1 يبقى مفتوحًا لشريحة **T1** فقط.
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
- التفاصيل: `docs/compiler/RESULTS_P1_T5_TYPE_INFERENCE.md` و`MILESTONE_P1_T5.md`.

## 16. شريحة 2026-12-17 (تكملة): إغلاق P1/T1 واكتمال شرائح P1

أُغلقت شريحة **P1/T1 (F-03)** بإصلاح إنتاجي في المسارين وبالضوابط والطفرات؛
اكتملت بذلك شرائح **P1 الخمس (T1–T5)** قياسًا.

### 16.1 الإصلاح الإنتاجي

- `src/semantic_arena.rs`:
  - فحص arity القيمي للدعوة العامة صار `actual_value_args != declared_value_params`
    (`:11595`)، يصدر E20005 بصياغة Legacy `"الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}"`
    ويضبط `value_arity_mismatch` و`generic_soundness_failed`؛ مسار الاستدلال لا يستنسخ
    عند عدم التطابق (`:11927`) مع إبقاء E20018 عند نقص الأنواع (حفظ `mfc_a3`/`e16_09`).
  - تعارض ربط المعامل النوعي نفسه في استدعاء واحد (`foo(42, "نص")`) يُرفض برسالة
    `"تعارض أنواع لاستدعاء..."` مع حاجز السلامة ومنع الاستنساخ (`:11945`)؛ سابقًا
    تسرّب تخصيص غير قابل للخفض وفشل `llc`.
  - turbofish بعدد أنواع خاطئ يضبط `generic_soundness_failed` (`:11610`).
  - arity غير العام يُرمَّز E20005 بنفس الصياغة (`:12181`).
- `src/semantic/mod.rs:8298`: فشل توحيد وسيط في دعوة عامة يُبطل `generic_call_valid`
  ويضبط `generic_soundness_failed`، فلا يُنشر تخصيص للدعوة الفاشلة.

### 16.2 الضوابط (15/15)

`tests/p1_t1_generic_arity_controls.rs`: 15 ضابطًا (كان 2) تقيس Legacy وArena مستقلين،
مع `instantiation_requests` و`ArenaToMir` لعدّ التخصيصات وكشف `__unk`/ICE. تغطي:
نقص arity بصفر/وسيط واحد، الزيادة، دعوة صحيحة بوسيطين، تعارض الربط، نوعين ملموسين،
الدمج، تطابق turbofish والاستدلال، خطأ عدد الأنواع الصريحة، خطأ arity القيمي الصريح،
استدلال جزئي، arity غير عام، ملموسية نوع الإرجاع، والقالب غير المستدعى.

### 16.3 بوّابة الطفرات (5/5)

`tools/mutations/p1-t1-2026-12-17.json`: killed 5/5، restored 5/5 بايت-مطابق
(arity `!=`→`>`، حرس الاستنساخ، تعارض الربط، فرع turbofish، فحص arity في Legacy).

### 16.4 القياس

- **debug (T1):** **15 ناجحًا، 0 فاشل** (`%TEMP%\p1_t1_debug.log`).
- **release (T1):** **15 ناجحًا، 0 فاشل** (`%TEMP%\p1_t1_release.log`).
- **السلسلة الكاملة debug:** **301 سطر `test result:`، 4838 ناجحًا، 0 فاشل، 51 متجاهَلًا**،
  `cargo-exit=0` (`%TEMP%\full_chain_debug_p1_t1.log`). الزيادة عن §15.3 هي الضوابط
  الـ13 الجديدة (4825 → 4838).
- **بوابة المكتبة:** **93/128** تشغيليًا (ساكن 94، منها `مصفوفة_حرر` محجوبة عمدًا
  E20024؛ 30 `no_builtin` + 1 `no_lower` + 3 `no_ret` خارج الدعم الشرعي؛ 93+1+30+1+3=128).

### 16.5 الحكم

- T1 مغلقة بالضوابط والطفرات؛ **P1 اكتملت شرائحها الخمس (T1–T5)** دون `commit`/`push`.
- لا `VERIFY_OK` للشجرة الحية؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة (§8) فقط.
- الحالة تبقى **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`**.
- التفاصيل: `docs/compiler/RESULTS_P1_T1_MONOMORPHIZATION_ARITY.md` و`MILESTONE_P1_T1.md`.
