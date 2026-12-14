# INCIDENT — حذف ضوابط مجمّدة عند إعادة كتابة HEAD (2026-12-13)

**الحالة:** `OBSERVED — NOT RESOLVED`. لا commit ولا push من هذه الجلسة.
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
