# قائمة مهام M1 — الوادي التنفيذي (tasks.md)

**المواصفة الأصل:** [spec.md](file:///a:/wtd/.trae/specs/M1_EXECUTABLE_CANYON/spec.md)
**قاعدة الترتيب:** مراحل مُعتمدّة كـ pipeline واحد (لا micro-gates) → Frontend unblock → Backend/Codegen → Capstones → **Verification واحدة لـ M1 كاملة**

---

## Task 0: التحقق من بيئة التنفيذ والاعتمادات (Sanity / Pre-requisite)

**الوصف:** إثبات أن البيئة تعمل وتوليد الأساسيات قبل أي إصلاح:
1. `cargo build -p shahin` يمرّ على الحالة الحالية قبل أي تعديل.
2. تسجيل مسارات الـ LLVM و w64devkit الموجودة.
3. التأكد من وجود اختبار `e19_option_result_contract.rs` فعلياً داخل `wtd/tests/`.
4. تشغيل اختبار واحد صغير معروف أنه يعمل (مثل اختبار Parser بسيط) كخط أساس.

**الحالة (Status):** `pending`
**الأولوية (Priority):** `medium` (سريع، يضمن أن أي أخطاء لاحقة ليست بيئية)
**يعتمد على (Depends On):** لا شيء.

### Test Requirements (محلية للمهمة — نوع `rule`)
| الرقم | النوع | الشرط | مصدر الدليل |
|---|---|---|---|
| TR-0.1 | rule | `cargo build -p shahin` يمرّ بدون أخطاء تجميع على الحالة الحالية. | output of `cargo build` + exit code 0. |
| TR-0.2 | rule | ملف `wtd/tests/e19_option_result_contract.rs` موجود على القرص (بما أنه غير متعقّب لحد الآن وفق السجل R0). | `Get-ChildItem a:\wtd\wtd\tests\e19_option_result_contract.rs` succeeds. |

**Completion Evidence:** (يملأ عند التنفيذ)

---

## Task 1: F1 — اعتبار `لا_شئ` (Token::None) كبداية تعبير صالحة ضمن العبارة `ارجع`

**الوصف:** إصلاح `parser.rs` حتى:
- `Token::None` تكون ضمن قائمة بدايات التعبير (داخل منطق `parse_return_statement` أو في `is_expression_start` بشكل آمن بحيث لا يُفسَّر `لا_شئ` السياق كـ None صالح بدون نوع).
- في دالة `parse_return_statement` (حول السطر 780)، عندما يكون بُعد كلمة `ارجع` توكن `لا_شئ`، يتم أخذها كقيمة إرجاع صريحة من النوع `Option::None` (وليس `return_value = None` يعني bare return).
- تحقق من أن هذا التعديل **لا يكسر** الاختبار السالب `e19_05_bare_none_without_context_is_diagnosed` (الذي يضع `لا_شئ` في سياق `متغير ش = لا_شئ` بدون نوع ويتوقع تشخيص "تعذر استنتاج نوع").

**ملفات اللمس المتوقعة:**
- [parser.rs](file:///a:/wtd/wtd/src/parser.rs) — فقط حول `is_expression_start` و `parse_return_statement`.

**الحالة:** `pending`
**الأولوية:** `high` (يمنع الحجرات من عبور Semantic حتى MIR)
**يعتمد على:** Task 0

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-1.1 | rule | دالة `parse_return_statement` تُرجع `Statement::Return(Some(...))` عندما يتبع كلمة `ارجع` توكن `لا_شئ`، وليس `Return(None)`. | AC-F1 |
| TR-1.2 | rule | الاختبار `e19_05_bare_none_without_context_is_diagnosed` يمرّ بعد التعديل (لا يكسر السلبيات). | AC-F1 (الفقرتان الثانية في وصف F1) |
| TR-1.3 | rule | عند تشغيل مسار التجميع حتى MIR لبرنامج `OPTION_PROGRAM` داخل e19، لا يظهر خطأ من النوع `رجع بدون قيمة`. | AC-F1 + AC-V1 |

**Completion Evidence:**

---

## Task 2: F2 — ربط أنماط `نتيجه<T,E>` (نجاح/فشل) و الرمز البديل `_` في Semantic binding

**الوصف:** تحديد المكان الذي يتم فيه ربط أنماط `بعض(ق)` في `خيار<T>` بشكل صحيح، ثم تطبيق **نفس المنطق** على أزواج النمط التالية بدون إعادة تصميم:
- `نجاح(خ)` → يُربِط المتغير `خ` كـ payload لنوع النجاح `T`.
- `فشل(رساله)` → يُربِط المتغير `رساله` كـ payload لنوع الفشل `E`.
- `فشل(_)` أو أي `_` داخل نمط → يعامل كـ wildcard "لا يُربِط شيئاً" ولا يُصْدِر خطأ "متغير غير معرّف: _".
- الضمان: دالة أو منطق الربط **لأنماط enum** هي نفسها لـ خيار و نتيجه؛ المشكلة هي أن enum `نتيجه` لم يُسجّل في جدول الأنماط المعالجة أو أن أسماء المتغيرات `خ`/`رساله`/`_` لا تمر عبر same binder path الذي يمر به `ق`.

**ملفات اللمس المتوقعة (ملزمة ألا تتجاوز هذه الملفات قدر الإمكان — ممنوع إعادة تصميم SemanticArena):**
- الملف الذي يحتوي على منطق "bind variant patterns inside match arms" (غالباً داخل [semantic_arena.rs](file:///a:/wtd/wtd/src/semantic_arena.rs) أو ملف [match_checker.rs](file:///a:/wtd/wtd/src/match_checker.rs) أو [convert.rs](file:///a:/wtd/wtd/src/convert.rs) للتحويل إلى Arena).
- إذا كان الخطأ في تحويل النمط من الـ AST القديم إلى Arena-based Node في `convert.rs`، يُصلح هناك فقط.

**الحالة:** `pending`
**الأولوية:** `high` (بدونه يبقى 6 أخطاء دلالية في Result probe ولا يُولَّد MIR)
**يعتمد على:** Task 0 (معرفية، ليس ترتيبًا صارمًا لكن يُشغّل بعده مباشرة)

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-2.1 | rule | برنامج `RESULT_PROGRAM` في e19 يمرّ Semantic مع `errors.is_empty()`. | AC-F2a + AC-F2b |
| TR-2.2 | rule | الذراع `فشل(_)` في برنامج RESULT_PROGRAM لا يُصدِر خطأ "متغير غير معرّف: _". | AC-F2c |
| TR-2.3 | rule | برنامج `OPTION_PROGRAM` لا يتأثر سلبًا (ربط `بعض(ق)` لا يزال صالحًا واختبارات Option كـ e19_01 و e19_04 و e19_05 لا تكسر). | (شرط عدم تراجع) جزء من AC-V2 |

**Completion Evidence:**

---

## Task 3: F3 — Lower Token::Print المبعوث `اطبع(...)` إلى نفس آلية الطباعة الموجودة (لا يُهْمَل)

**الوصف:** تتبع مسار Token::Print من:
1. [parser.rs](file:///a:/wtd/wtd/src/parser.rs) `parse_print_statement` (1071) → إنشاء Statement/Node Print صحيح.
2. ثم في مسار `ast_to_mir.rs` أو `arena_to_mir.rs` أو Lowering الذي يحول Print إلى استدعاء دالة → التأكد من أنه:
   - إذا كان الوسيط `عدد/عدد32/عدد64` → يستدعي wrapper اطبع_عدد أو print_i64 مباشرة.
   - إذا كان `عشوائي/عشوائي64` → wrapper اطبع_عشوائي أو print_double.
   - إذا كان `نص` → wrapper اطبع_نص أو print_str الداخلي.
- **ممنوع:** إنشاء دالة runtime جديدة؛ يجب أن يستخدم نفس builtin registry أو نفس طريقة الاستدعاء المستخدمة لـ `اطبع_عدد` و `اطبع_نص`.
- الهدف: في LLVM IR الناتج لبرنامج يستخدم `اطبع(قيمة)` يظهر `call ... @print_i64` أو wrapper `@w_x627x637x628x639_x639x62fx62f` (اسم `اطبع_عدد` بعد التعقيم) مع تمرير القيمة الصحيحة.

**ملفات اللمس المتوقعة:**
- `ast_to_mir.rs` أو `arena_to_mir.rs` أو ملف Lowering يُحَوِّل Token::Print إلى Rvalue/Call الموجودة.
- إذا كان الخطأ في التحويل إلى Arena في `convert.rs` فيُصلح هناك فقط.

**الحالة:** `pending`
**الأولوية:** `high` (بدونه يخرج الملف التنفيذي ولا يطبع أي شيء → يفشل AC-V1 و AC-F3)
**يعتمد على:** Task 0

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-3.1 | rule | نص الـ IR المنتج لبرنامج يحتوي على `اطبع(42)` يحوي على استدعاء فعلي لدالة طباعة (`print_i64` أو wrapper اسم `اطبع_عدد` المعقم أو دالة طباعة نص إذا كان الوسيط نص). | AC-F3 |
| TR-3.2 | rule | تشغيل الملف التنفيذي لبرنامج يحتوي على `اطبع(قيمة)` وحده يُخرج القيمة في stdout (لا يخرج شيئًا فارغًا). | AC-F3 البعد التنفيذي |
| TR-3.3 | rule | الدوال الرسمية `اطبع_عدد` / `اطبع_نص` لا تتأثر — أي أن اختباراتها القديمة تستمر في المرور (لا تراجع). | جزء من AC-V2 |

**Completion Evidence:**

---

## Task 4: F4 — إعداد واجهة Qamar للاختبارات + Fixture قابل للتجميع

**الوصف:** ينجز نقطتين من القرار الإداري F4:
1. **تأكد من قابلية الوصول إلى Qamar API:** في [lib.rs](file:///a:/wtd/wtd/src/lib.rs) و [qamar/mod.rs](file:///a:/wtd/wtd/src/qamar/mod.rs) و [qamar/compile.rs](file:///a:/wtd/wtd/src/qamar/compile.rs) → التأكد من:
   - `pub mod qamar;` موجود في `lib.rs` (هو موجود فعلياً حسب السجل R0).
   - داخل `qamar/mod.rs` يتم عمل `pub mod compile;` و `pub use compile::{compile_to_exe, run_exe};` بحيث يكون المسار `shahin::qamar::compile::{compile_to_exe, run_exe}` صالحاً من الاختبارات.
2. **Fixture قابل للتجميع:** إذا كان اختبار `e19_option_result_contract.rs` يحتوي على أي استخدامات لـ API غير موجودة (مثل `HashMap` أو imports إضافية غير صالحة)، تُصلح بحسب الـ public API الفعلي داخل الشجرة (لا يتم أبداً "تعديل البرنامج لإخفاء عيب Frontend").
3. Bonus (إذا تيسر): إضافة ملف الاختبار إلى Git index بحيث لا تبقى `??` غير متعقبة (أو على الأقل توثيق السبب إذا بقي غير متعقّب لأسباب خارجية).

**ملفات اللمس المتوقعة:**
- [lib.rs](file:///a:/wtd/wtd/src/lib.rs) (فقط إذا لم يكن qamar/compile/pub).
- [qamar/mod.rs](file:///a:/wtd/wtd/src/qamar/mod.rs) — إعادة تصدير compile submodule كعام.
- [tests/e19_option_result_contract.rs](file:///a:/wtd/wtd/tests/e19_option_result_contract.rs) — إصلاح imports فقط (لا تُعدّل برامج الاختبار نفسها لخداع العيوب).

**الحالة:** `pending`
**الأولوية:** `high` (بدونه لا يمكن تشغيل الاختبارات التنفيذية e19_01b / e19_02b / e19_06 أصلاً)
**يعتمد على:** Task 0

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-4.1 | rule | أمر `cargo test -p shahin --test e19_option_result_contract --no-run` يمرّ (قابل للتجميع بدون unresolved import). | AC-F4a |
| TR-4.2 | rule | كتابة ملف Rust صغير في tests/ (أو اختبار وحدة مختصر) يُستورد فقط `use shahin::qamar::compile::{compile_to_exe, run_exe};` ويتجمّع — كدليل مستقل على أن المسار متاح. | AC-F4b |
| TR-4.3 | rule | لا يتم تعديل برنامج CAPSTONE_PROGRAM نفسه (نصوص البرامج في الثوابت OPTION_PROGRAM / RESULT_PROGRAM / CAPSTONE_PROGRAM) لإخفاء عيوب F1–F3 — فقط إصلاح imports. | شرط نزاهة ضمني للـ Q/C، جزء من AC-R1. |

**Completion Evidence:**

---

## Task 5: B1 — إصلاح عدم تطابق نوع الإرجاع void ↔ i64 في تعريف واستدعاء الدوال (mir_to_ir.rs)

**الوصف:** داخل [mir_to_ir.rs](file:///a:/wtd/wtd/src/mir_to_ir.rs):
1. تحديد المكان الذي يُحسب فيه نوع الإرجاع (يوجد دالة حول السطور 914–938 التي تُعيد افتراضيًا `"i64"`). يجب أن تعيد `"void"` عندما تكون الدالة void فعليًا (بدون قيمة إرجاع).
2. عند توليد `define ... @اسم_الدالة`:
   - إذا كان الإرجاع void → `define void @fn(...)`.
   - وفي النهاية `ret void`.
3. عند توليد الاستدعاءات `call ... @fn()`:
   - إذا كان الإرجاع void → `call void @fn(...)` (بدون تخزين ناتج في متغير).
   - **لا يُسمح** بالخلط بين `define i64 @void_fn()` و `call void @void_fn()` أو العكس.
- ملاحظة: هذا العيب لا يمنع تشغيل البرامج الآن لكنه خرق لـ ABI contract ويجب إصلاحه ضمن M1.

**ملفات اللمس المتوقعة:**
- فقط [mir_to_ir.rs](file:///a:/wtd/wtd/src/mir_to_ir.rs).

**الحالة:** `pending`
**الأولوية:** `medium` (عيب حقيقي لكنه لا يمنع الحجرات من العمل حالياً)
**يعتمد على:** Task 0

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-5.1 | rule | توليد IR لدالة void بسيطة يحتوي على `define void @...` و `ret void`. | AC-B1 |
| TR-5.2 | rule | استدعاء ذات الدالة `void` في caller يظهر `call void @...` و **لا** يظهر `%result = call i64 @void_fn()`. | AC-B1 |
| TR-5.3 | rule | للدالات التي تعيد `عدد` أو ما يشبهها (ليست void) — لا يتغير سلوكها: `define i64` / `ret i64 X` / `%r = call i64 @...`. | عدم تراجع، جزء من AC-V2. |

**Completion Evidence:**

---

## Task 6: B2 — إصلاح توليد Rvalue::Cast الخاطئ + اختبار وحدة يثبت الصحة

**الوصف:** داخل [mir_to_ir.rs](file:///a:/wtd/wtd/src/mir_to_ir.rs) حول السطور 2294 (`Rvalue::Cast(_, operand, _ty_id)` → يُنْتِج `%N = i64 %val` الخطأ):
- يُكتب منطق صحيح يعتمد على نوع المصدر ونوع الوجهة:
  - عدد (i64) → عشوائي (double): `sitofp i64 %val to double`.
  - عشوائي → عدد: `fptosi double %val to i64`.
  - تغيير عرض أعداد متوافقة: `trunc` أو `zext` أو `sext` حسب الحاجة (إذا لم يكن هناك معلومات كافية، يكون الافتراضي `%N = bitcast ...` للأنواع المتوافقة في الحجم أو يُصْدِر Cast صالح وآمن للعمليات المدعومة).
  - **يجب ألا يُستخدم النوع كـ opcode أبداً.**
- إنشاء اختبار وحدة موحّد (أو test داخل `#[cfg(test)] mod tests {}` في mir_to_ir.rs) يمرِّر `Rvalue::Cast(..)` بأنواع معروفة ويتحقق من أن السطر في `ir_lines` يبدأ بصيغة `%رقم = opcode_sالحح ... to نوع_الوجهة` وليس `%رقم = نوع ...`.

**ملفات اللمس المتوقعة:**
- فقط [mir_to_ir.rs](file:///a:/wtd/wtd/src/mir_to_ir.rs).

**الحالة:** `pending`
**الأولوية:** `medium` (غير قابلة للوصول الآن لكن عيب حقيقي يجب تثبيت سلوكه الصحيح)
**يعتمد على:** Task 0

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-6.1 | rule | وجود اختبار وحدة يعطِّي `Rvalue::Cast(i64 operand إلى double)` ويتحقق أن السطر الناتج لا يطابق Regex `%[0-9]+ = (i32|i64|double|ptr|void) %`. | AC-B2 |
| TR-6.2 | rule | نفس الاختبار يتحقق أن السطر يحتوي على opcode صالح كـ `sitofp` / `fptosi` / `bitcast` / `trunc` / `zext` / `sext` (واحد منها على الأقل). | AC-B2 |
| TR-6.3 | rule | لا يوجد regressions في الأبواب الأخرى: جميع اختبارات MIR→IR السالبة والموجودة تمرّ بعد الإصلاح. | جزء من AC-V2. |

**Completion Evidence:**

---

## Task 7: V1 — تشغيل الحجر الركني e19_06 end-to-end + الأبواب التابعة e19

**الوصف:** بعد إكمال Tasks 1–6:
1. تشغيل `e19_01_option_some_none_match_to_mir` و `e19_01b_option_executable_prints_matched_values`.
2. تشغيل `e19_02_result_distinct_t_e_match_to_mir` و `e19_02b_result_executable_selects_both_sides`.
3. تشغيل `e19_03_generic_ctor_function_specializes`.
4. تشغيل `e19_04_string_option_does_not_break_ownership`.
5. تشغيل السالبين `e19_05_bare_none_without_context_is_diagnosed` و `e19_05b_wrong_payload_kind_is_rejected_by_return_check`.
6. تشغيل **الحجر الركني الرئيسي:** `e19_06_capstone_real_program_runs_end_to_end`.
- يتم تسجيل المخرجات (stdout) لكل اختبار كـ دليل.

**الحالة:** `pending`
**الأولوية:** `high` (هو هدف M1 النهائي)
**يعتمد على:** Tasks 1, 2, 3, 4 (Frontend unblock + Fixture) + Tasks 5, 6 (Backends، مرجحة لكن يُفضّل إكمالها قبل V1 لتجنب إعادة التشغيل)

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-7.1 | rule | `e19_06_capstone_real_program_runs_end_to_end` يمرّ: stdout يحتوي على `"30"`, `"25"`, `"-2"`, `"-4"` و **لا** يحتوي على `"-1"` ولا `"-3"`. | AC-V1 |
| TR-7.2 | rule | الأبواب 01 إلى 04 جميعها تمرّ (Option/Result/Generic/Ownership) بدون أخطاء. | AC-R2 البعد 2. |
| TR-7.3 | rule | السالبين 05 و 05b يمرّان (لا يكسر التشخيص السلبي). | عدم تراجع تشخيصي، جزء من AC-V2. |

**Completion Evidence:**

---

## Task 8: V2 — Full Regression مرجعي + تقرير إثبات نهائي لـ M1

**الوصف:** بعد اجتياز V1 بنجاح، تشغيل مجموعة الاختبارات المرجعية التالية (وفقاً للإجابة الافتراضية في Q1 spec.md):
1. `cargo test -p shahin --lib` — مكتبة shahin بأكملها (إذا كانت تستغرق وقتًا طويلاً أو تسبب نفاد ذاكرة على الجهاز الحالي، نستخدم المجموعة التالية كبديل معتمد: C5x + Gx + E1x الأساسية).
2. تسجيل عدد الاختبارات الناجحة مقابل عددها قبل M1 (من الحالة الأساسية في Task 0) للتأكد من عدم وجود تراجع صافي.
3. كتابة **تقرير إثبات واحد** لـ M1 كامل يجمع كل Completion Evidence من Tasks 1–8 ويُجهَّز ليُرفَع إلى القائد كدليل إغلاق M1.

**الحالة:** `pending`
**الأولوية:** `high` (بدونه لا يمكن إغلاق M1 — Rule "لا تعتبر M1 مغلقاً بدون Evidence Report واحد")
**يعتمد على:** Task 7 (V1)

### Test Requirements
| الرقم | النوع | الشرط | ربطه بمعيار القبول |
|---|---|---|---|
| TR-8.1 | rule | عدد الاختبارات الفاشلة في مجموعة الاختبارات المرجعية = 0. | AC-V2. |
| TR-8.2 | rubric | **AC-R1 / درجة الالتزام بأقل تغيير ممكن (0–2)**. يجب الحصول على 2. | AC-R1 (threshold ≥ 2). |
| TR-8.3 | rubric | **AC-R2 / سلامة خط الأنابيب (0–2)**. يجب الحصول على 2. | AC-R2 (threshold ≥ 2). |
| TR-8.4 | rubric | **AC-R3 / جودة الأدلة (0–2)**. يجب الحصول على 2. | AC-R3 (threshold ≥ 2). |

**Completion Evidence:**

---

## ملخص الاعتماد (DAG)

```
Task 0 ──► Task 1 (F1) ─┐
        ├──► Task 2 (F2) ├──► Task 7 (V1: الحجر الركني e19_06) ─► Task 8 (V2: Regression + تقرير نهائي)
        ├──► Task 3 (F3) ─┘                                 ▲
        ├──► Task 4 (F4) ─┘                                 │
        └──► Task 5 (B1) + Task 6 (B2) ────────────────────┘ (مُفضّل إكمالها قبل V1 لتجنب إعادة التشغيل)
```

---

## التحكم في الحالة (Status Machine) — ملاحظات للمنفذ

- الحالات المسموحة: `pending` → `in_progress` → `completed` أو `blocked`.
- إذا واجهت مهمة عائقاً، أضِف حقول `Blocked By: ...` و `Unblock Condition: ...` تحت هذا العنوان في المهمة المعنية، ولا تحوّلها إلى completed.
- `cancelled` مسموح فقط بموافقة صريحة من القائد + سبب واضح مسجّل في سطر `Cancellation Reason: ...` داخل المهمة.
