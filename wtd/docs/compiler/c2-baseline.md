# C2 — خط الأساس المعتمد (Baseline Checkpoint)

> **التاريخ:** 2026-08-08
> **الغرض:** نقطة انطلاق موثقة لـ C2 (Advanced Const Evaluation) — حتى يمكن لاحقًا
> إثبات بدقة أن C2 لم تكسر ما كان صحيحًا قبلها. يُسجَّل قبل أي تعديل كود C2.

---

## 1. نقطة git

| العنصر | القيمة |
|--------|--------|
| HEAD | `48c46c5` — `feat(diagnostics): complete I9.4 diagnostic polish` |
| الفرع | `milestone/i9.3` |
| الوسم | `v0.12-i9.4-diagnostic-polish` (annotated، يشير إلى HEAD نفسه) |
| السلسلة | `v0.11-i9.3 → C1b/I9.4 → v0.12-i9.4 → C2` |
| push | لا push إلى `origin` (قرار معلّق منفصل) |

## 2. البوابات المقاسة (verifications فعلية بتاريخ اليوم)

| البوابة | النتيجة |
|---------|---------|
| `cargo test --locked --lib` | **1177 passed / 0 failed / 7 ignored** |
| `xtask parity-report` | raw (production) **Gap = 0** (Baseline 449 → Current 0) |
| `xtask certify --fast` | **Level 3 — Security Certified — PASS** |
| `xtask certify --release` | **Level 6 — Production Grade — PASS** |
| Ownership Signature | 242 دالة / 262 توقيع مسجَّل / **Missing = 0** ✓ |
| Stress | `certify --release` شغّل stress_tests بنجاح ✓ |

## 3. حالة الشجرة عند الإغلاق (معروفة ومقصودة — لا نلمسها)

| العنصر | التصنيف |
|--------|---------|
| `M src/main.rs` (غير مرحلة) | **بقايا جلسة استقرار قديمة** (خيط 512MB للمكدس، `SH_PARSER_DBG`، `exit(1)`، تحويل أخطاء mir-validate بعد canonicalize إلى تحذيرات) — خارج commit، تُستبعد من C2 |
| `?? STABILIZATION_ROADMAP.md` | **وثيقة تاريخية مقصودة** (2026-08-02) من مرحلة "استقرار-أولًا"؛ استُبدلت بمنهج الدورات المحكومة بالبوابات |

لا reset ولا stash ولا حذف لأي منهما.

## 4. ماذا يعني "لم تكسر شيئًا"

بعد كل تعديل C2 يجب أن تبقى خضراء:
- 1177+ اختبارًا (لا انحدار)
- parity Gap = 0
- certify fast + release PASS
- لا تغيير في دلالة الأسماء المُسماة (mangling) للأنواع غير-const

---

## 5. البداية الحمراء لـ T2–T8 (TDD — مثبتة بتاريخ اليوم)

> قبل أي تنفيذ D1→D6، كُتبت اختبارات T2–T8 (Pipeline-Level عبر `analyze(source)` في
> `semantic_arena.rs`) وأُكد أنها حمراء **للسبب الصحيح** (بدون ICE/crash).

| الاختبار | العقد | سبب الاحمرار الحالي (المقيس) |
|----------|-------|-------------------------------|
| `test_c2_t2_array_size_const_expression` | `مصفوفة[عدد, 2+3]` → حجم يُقيَّم = 5 | لا يوجد `Array(_, Some(Binary))` في جدول الأنواع — لا دعم لتعبير الحجم |
| `test_c2_t3_const_division_by_zero` | `ثابت س: عدد = 2/0` → E20015 | لا تشخيص E20015 (لا بيان `ثابت` على مستوى الجملة أصلاً) |
| `test_c2_t4_const_overflow` | `ثابت س = 18446744073709551615 + 1` → E20014 | لا تشخيص E20014 |
| `test_c2_t5_unknown_name_in_size` | `مصفوفة[عدد, 2+ي]` → E20016 | لا تشخيص E20016 |
| `test_c2_t6_function_call_in_const_expression` | `مصفوفة[عدد, عدد() + 1]` → E20013 | لا تشخيص E20013 |
| `test_c2_t7_enum_discriminant_const_expression` | `نوع لون { أحمر = 1+1, أزرق = 2 }` → تمييزان [2,2] | التمييزان الحاليان [0,1] (إهمال صامت للتعبير) |
| `test_c2_t8_enum_discriminant_function_call` | `نوع لون { أحمر = دالة() }` → E20013 (لا صمت إلى 0) | لا تشخيص إطلاقاً (صمت) |

**القياس بعد الكتابة:** `cargo test --locked --lib` = **1177 passed / 7 failed / 7 ignored**
— الفشل السبعة هي T2–T8 حصرياً، لا انحدار جانبي.

**اكتشافان لسان غير موثقين (مهمان للـ D1/D3/D5):**
1. **كلمة المفتاح الصحيحة للـ enum هي `نوع` وليست `تعداد`** — lexer.rs:356 يربط `نوع`→`Token::Enum`؛
   أمثلة RFC/الوثائق تستخدم `تعداد`، وستُصحَّح أو توثق. (T7/T8 مكتوبان بـ `نوع`.)
2. **`ثابت` معروف للـ lexer (`Token::Const`، lexer.rs:378) والـ arena visitor لديه أصلًا
   `visit_const_statement` (semantic_arena.rs:2575) و`DeclarationKind::Constant` (141)،
   لكن **parser لا يملك ذراع `Token::Const`** في `parse_statement` (parser.rs:473) —
   لذا `ثابت س = ...` يمر حالياً كتعبير غير معرّف. نقاط الربط D1 موجودة مسبقاً.

---

## 6. D6 — Diagnostic Contract (مثبت، بدون تنفيذ الميزة)

> D6 نُفذ كبنية تحتية مستقلة: عقد الأكواد E20013..E20017 ثابت ومختبر، بينما
> الميزات نفسها (D1–D5) لم تُربط بعد. الحالة المتوقعة الآن: اختبارات العقد
> خضراء + T2–T8 تبقى حمراء لأن الميزة غير منفذة (لا لأن العقد مفقود).

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| إثراء تصنيف المحرك: `ConstError::DivisionByZero` (تمييز E20015 عن E20017 بدقة) | `src/const_eval.rs` (enum + div/rem-by-zero + تحديث اختباري T1) | ✅ |
| جدول الأكواد الثابت + الخريطة + الرسائل العربية المنظمة | `src/const_diag.rs` (جديد، مُصرَّح في lib.rs) | ✅ |
| بثّ منظم مُرمّز (helper `emit_const_error` + موضع NodeId) | `src/semantic_arena.rs` | ✅ (مستهلك من D1–D5) |
| عرض `[E200xx]` في CLI (human/JSON) + اختبار | `src/diagnostic_renderer.rs` | ✅ |
| `--explain E20013..E20017` | `docs/errors/E20013.md..E20017.md` (جديد) | ✅ |
| اختبار عقد البث (كود + موضع + لا ICE) | `test_c2_d6_coded_diagnostic_emission` | ✅ |

**القياس بعد D6:** `cargo test --locked --lib` = **1182 passed / 7 failed / 7 ignored**
— الفشل السبعة هي T2–T8 حصراً (الميزة غير منفذة)، واختبارات العقد D6 (5) خضراء.

**نقاط القرار المُثبتة:**
- الخريطة: NotConstExpression→E20013، Overflow→E20014، DivisionByZero→E20015،
  UnknownConstant→E20016، InvalidOperation/TypeMismatch→E20017 (زوج يشتركان بنفس النص).
- المحرك يبقى نقيًّا (يرجع `ConstError`)؛ الطبقة `const_diag` هي العقد الوحيد للترجمة إلى
  ErrorCode/رسالة — لا ظهور لرسالة engine خام في أي موضع.

---

## 7. D1 — إغلاق فجوة الـ pipeline لـ `ثابت` (Parser + AST + Semantic)

> النطاق الجراحي: parser arm + AST `ConstStatement` + convert + semantic visitor
> + تسجيل الهوية canonical. **لا** binary const expressions / array-size / enum
> discriminants / optimizer / const-fn / أي إعادة تصميم لـ const_eval.
> التقييم مؤجل عمدًا إلى D2 (الحالة 🟡 كما في معيار النجاح).

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| ذراع `Token::Const` + `parse_const_statement` | `src/parser.rs` (بعد `parse_var_statement`) | ✅ |
| AST `ConstStatement` (يجري عبر Normalizer أيضًا) | `src/ast.rs` + `src/normalizer.rs` arm | ✅ |
| convert → `Node::ConstStatement` | `src/convert.rs` | ✅ |
| visitor + `DeclarationKind::Constant` | `semantic_arena::visit_const_statement` | ✅ |
| هوية canonical `SymbolKind::Constant` → `ConstantId` (ADR-024) | `semantic_arena.rs` + `register_constant` الموجود | ✅ |
| MIR: لا ICE (كان ICE-028 في Normalizer) | `normalizer.rs` | ✅ (بلا سقوط صامت: القيمة تُمرر للـ lowerer كما Let؛ الاستخدام 🟡 D2+) |
| اختبارات D1 (خضراء) | `test_c2_d1_const_parse_ast_declaration`, `test_c2_d1_const_bad_value_no_runtime_fallback` | ✅ |

**القياس بعد D1:** `cargo test --locked --lib` = **1184 passed / 7 failed / 7 ignored**
— الفشل السبعة T2–T8 حصراً، وتغيّر سردية كلٍّ منها إلى "الميزة غير منفذة":
T3/T4/T5/T6 الآن **تَنظّف التحليل والتسجيل** وتفشل فقط لغياب التقييم (`Diagnostics: []`)،
T2/T7/T8 تنتظر D3/D5. `test_arena_to_mir_const` (كان يمرر لسقوط `ثابت` بصمت) صار
يمارس عقدة حقيقية عبر Normalizer → convert → MIR.

**parity:** لم يتغير — المصدر الإنتاجي `combined_self_host.sha` لا يحتوي كلمة
`ثابت` (ظهوراتها الخمسة: معرفات/سلاسل/تعليقات)، واختبارات parity خضراء (5/5).

**regressions: 0** — 1184 = أساس 1177 + D6(5) + D1(2).

---

## 8. D2 — ربط المحرك الوحيد بالتقييم (evaluate → ConstantValue)

> D2 جعل `const_eval::evaluate` هو **المحرك الرسمي الوحيد** لتقييم الثوابت في Shahin:
> `visit_const_statement` يبني `ConstExpr` من العقدة ويستدعي `evaluate` — لا يوجد
> محرك ثانٍ، ولا أي حساب حسابي داخل الـ arena.

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| `evaluate()` production call | `semantic_arena::visit_const_statement` (من يرجّع `ConstExpr` ← `const_eval::evaluate`) | ✅ |
| تخزين `ConstantId → ConstValue` | حقل `pub constant_values: HashMap<ConstantId, ConstValue>` — سجل دائم، لا جداول مؤقتة | ✅ |
| Constant lookup | `symbols.lookup_constant` → `constant_values.get(cid)` | ✅ (سيبني عليه D4) |
| E20013..E20017 عبر `emit_const_error` | فشل التقييم ⇒ `emit_const_error(err, Some(value))` — رسالة منظمة، بلا رسالة engine خام | ✅ |
| لا array sizes / لا enum discriminants | T2 (D3)، T7/T8 (D5) لم تُلمس | ✅ |
| عدم ازدواج التشخيص | عند فشل التقييم لا تتم زيارة العقدة ⇒ لا `متغير غير معرّف` زائد فوق E20016 | ✅ |

**القرارات المُثبتة (توافق مع RFC §5/§6، مع قيد الـ lexer):**
- **T4**: صيغة RFC `18446744073709551615 + 1` غير ممكنة لأن الـ lexer يحلل الأعداد إلى
  `i64` (`read_number` → `unwrap_or(0)`)؛ استُبدل التثبيت بـ `9223372036854775807 * 3`
  (= `i64::MAX * 3` يتجاوز u64) — نفس السبب الجذري (تجاوز u64 في engine) ⇒ E20014.
- **T5/T6**: أعيدت صياغتهما على مسار الإعلان `ثابت` بدل `مصفوفة[..]` (حجم المصفوفة = D3/D4):
  T5 = `ثابت س: عدد = م` ⇒ E20016، T6 = استدعاء دالة في المقيّم ⇒ E20013.
- توقيت الربط: بالترتيب التصريحي (بيئة التقييم تُبنى من الثوابت المقيَّمة سابقًا) —
  مرجع أمامي لاسم ثابت ⇒ E20016 كالمتعارف.

**القياس بعد D2:** `cargo test --locked` = **1191 passed / 3 failed / 7 ignored**
— الفشل الثلاثة T2 (D3) وT7/T8 (D5) حصراً؛ T3/T4/T5/T6 تحوّلت إلى **GREEN**.
1191 = أساس 1184 + D2(3) + T3..T6(4). اختبارات D2 الجديدة:
`test_c2_d2_const_evaluated_and_stored`، `test_c2_d2_const_single_engine`،
`test_c2_d2_const_unknown_single_diagnostic`.

**parity:** دون تغيير (لا `ثابت` في المصدر الإنتاجي) — parity 5/5 خضراء.

**regressions: 0.**

---

## 9. D3 — أحجام المصفوفات الثابتة عبر المحرك الوحيد (T2 → GREEN)

> D3 جعل `مصفوفة[عدد, 2+3]` تمر عبر **المحرك الوحيد** `const_eval::evaluate` إلى حجم
> مُقيَّم (النتيجة 5) — بلا محرك ثانٍ، بلا fallback إلى 0، بلا تعديل
> MIR/optimizer/mangling. التصميم المعتمد: **التقاط النص** — لا تمرير عقدة الحجم عبر
> `TypeAnnotation.params` (تبقى `Vec::new()`).

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| `parse_type_name` يجمع **النص الكامل** لرموز `[...]` مع عمق الأقواس → `"مصفوفة<عدد, 2+3>"` | `src/parser.rs` (إعادة كتابة، ~2041) | ✅ |
| `parse_var_statement`: إعلان موسوم بلا مُهيّئ مسموح؛ بدون annotation يبقى `= value` إلزاميًا | `src/parser.rs` (~604) | ✅ |
| قيمة اصطناعية `Node::TypeAnnotation` للإعلان الموسوم بلا قيمة | `src/convert.rs` `convert_stmt` | ✅ |
| `resolve_annotation_kind` / `resolve_array_annotation` / `resolve_element_kind` (متداخلة = matrix) | `src/semantic_arena.rs` (بعد `emit_const_error`) | ✅ |
| Gramar حجم D3 (literal \| اسم \| ثنائي `+ - * / %` بلا أقواس) → `ConstExpr`، والأسبقية عبر `find_top_level_op` (أقصى يمين) | `const_expr_from_size_text` + `parse_size_binary` + `find_top_level_op` | ✅ |
| التقييم عبر **المحرك الوحيد**: `evaluate(expr, &const_environment())` → `ConstExpr::Literal(v)` | `evaluated_size_from_text` | ✅ |
| الفشل → `emit_const_error` (E20013..E20017) مع `None` | `evaluated_size_from_text` | ✅ |
| `is_array_base` يعرّب الحرف أولاً (`ه`→`ة` قبل المطابقة) | `src/semantic_arena.rs` | ✅ |
| تطبيع الأقواس `[]`→`<>` في `split_generic_annotation` (المجمّع يلتقط المتداخل خامًا) | `src/semantic_arena.rs` | ✅ |
| اختبارات D3 (خضراء) | `test_c2_d3_array_size_literal`, `_binary_precedence`, `_division_by_zero`, `_overflow`, `test_c2_d3_matrix_type` | ✅ |

**خطآن مُكتشفان ومُصححان أثناء التنفيذ (مثبتان):**
1. **نص الأساس مُعرَّب**: الـ lexer/parser يُخرج `مصفوفه` (بـ `ه`)، فكان المطابقة ضد
   `مصفوفة` تفشل بصمت ⇒ أُضيف `normalize_arabic_name` (ه→ة) في `is_array_base`.
2. **تقدّم الرمز في `parse_var_statement`**: كانت إعادة الكتابة تتقدم خطوة واحدة فقط بعد
   الاسم، فتقف عند `=` وتُسقط الجملة كاملة (declarations فارغة، valid=true بلا تشخيص —
   صامت). الصحيح خطوتان (الوصول إلى `=` ثم تجاوزه) — يعادل `expect_peek(Assign)`+
   `next_token()` القديم. كشفه انحدار `test_c2_d6_coded_diagnostic_emission` و
   `test_semantic_arena_basic` (نفس العقدة `متغير س = 42`).

**القياس بعد D3:** `cargo test --locked` = **1197 passed / 2 failed / 7 ignored**
— الفشلان T7/T8 (D5، enum) حصرًا؛ **T2 تحوّل إلى GREEN**. 1197 = أساس 1191 + D3(6).
اختبارات D3 الجديدة: literal `5`، أسبقية `2+3*2`=8، E20015 (`4/0`)، E20014
(`i64::MAX * 3`)، matrix `مصفوفة[مصفوفة[عدد, 4], 8]`.

**parity:** 5/5 خضراء — دون تغيير (المصدر الإنتاجي لا يحتوي `مصفوفة[..]` بحجم تعبيري).

**regressions: 0** (تأكد بحكم الأرقام: لا فشل جديد خارج T7/T8، ولا فشل في الدالات
الموجودة مسبقًا).

**حدود D3 (مقصودة، تُفتح في D4+):** الأحجام التعبيرية لا تدعم الأقواس بعد
(`(ن + م) * 2` غير مدعوم — اختبار مستقبلي `#[ignore]`)؛ أسماء الثوابت `ثابت` في الحجم
تُحل لاحقًا (D4). قواعد الحجم التعبيري: literal، اسم، أو شجرة ثنائية.

---

## 10. D4 — أسماء الثوابت في أحجام المصفوفات (D2 × D3 — Value-Constrained Types)

> D4 يربط النصفين: حجم المصفوفة قد يكون **اسم ثابت** `مصفوفة[عدد, حجم]`، ويُقيَّم عبر
> **القيمة المخزنة** التي وثّقها D2 (`constant_values[حجم]`) — وليس بإعادة حساب مُهيّئ
> الثابت. الخط: `حجم → ConstantId → ConstEnvironment/constant_values → ConstValue::Int(5)`
> → `Array<عدد, 5>`. بلا fallback إلى 0، وبلا محرك ثانٍ.

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| `resolve_const_names(expr)`: كل `ConstExpr::Name` → `symbols.lookup_constant` → `ConstantId` → `constant_values.get` → `ConstExpr::Literal(v)`؛ أي غياب (غير مُسجَّل أو مُسجَّل بلا قيمة) → `ConstError::UnknownConstant` | `src/semantic_arena.rs` (~2180) | ✅ |
| `evaluated_size_from_text`: `const_expr_from_size_text` ← `resolve_const_names` ← `evaluate(..., &const_environment())` — def/use بلا إعادة تقييم | `src/semantic_arena.rs` | ✅ |
| عقد الإبلاغ: غير معروف/معرَّف لاحقًا → **E20016**؛ الثابت غير الصالح يحافظ على E20013..E20017 (لا حجم 0 أبدًا) | `src/semantic_arena.rs` + `const_diag.rs` | ✅ |
| اختبارات D4 (خضراء، 7) | `test_c2_d4_size_uses_constant`, `_uses_evaluated_constant` (`ثابت حجم = 2+3`), `_unknown_constant` (E20016), `_forward_reference` (E20016), `_invalid_constant_no_fallback` (E20015+E20016 بلا حجم 0), `_constant_chain` (`ثابت أ=2`, `ثابت ب=أ+3`), `_identity_unifies_with_literal` (`حجم` ≡ `5` → TypeId واحد) | ✅ |

**عطب مُكتشف ومُصحح (فئة silent-loss التي تكررت):**
- `parse_type_name` كانت تتقدّم **بعد** `]` المُغلِق (آخر رمز من النوع)، بينما المسار
  `= value` والأنواع البسيطة يتركان المؤشر **على** آخر رمز. النتيجة: `متغير أ: مصفوفة[عدد, حجم]`
  بلا قيمة، تليها جملة أخرى، كان المؤشر بعد `]` — ثم تقدّم `parse_program` مرة إضافية
  فيقفز كلمة الجملة التالية (`متغير ب: ...` تُفسَّر خطأً كتعريفات `ب` ثم `]` + تشخيصات زائفة
  `"متغير غير معرّف"`). كشفه `test_c2_d4_size_identity_unifies_with_literal`.
- **الإصلاح**: `parse_type_name` تترك المؤشر **على** `]` (عقد متسق: "المؤشر على آخر رمز
  من النوع") — يُطابق مسار الاسم البسيط ويُصلح أيضًا حقول الهياكل من نوع مصفوفة
  (انحدار كامن سابق: رمز ما بعد `}` كان يُفقد في فحص `RBrace`). كل مواقع الاستدعاء
  التسعة عشر إمّا peek-based (لا تتأثر) أو استفادت من الاتساق الجديد.

**القياس بعد D4:** `cargo test --locked` = **1204 passed / 2 failed / 7 ignored**
— الفشلان T7/T8 (D5، enum) حصرًا. 1204 = أساس 1197 + D4(7). اختبارات D4 الجديدة:
اسم الثابت، ثابت مُقيَّم `2+3`، E20016 (غير معروف ولاحق)، E20015+E20016 بلا fallback،
سلسلة ثوابت، وتطابق الهوية `حجم` ≡ `5` (TypeId واحد — إثبات القيمة العملية لـ ConstantId).

**parity:** 5/5 خضراء — دون تغيير. **regressions: 0** (كامل الـ integration:
golden 3، ice×2=8، lang_validation 3، long_running_stress 2، ownership 16،
quality_million_fuzz 1 (683s)، quality_stress_projects 5، self_host 1، stress_recursion 8،
test_alpha 1، test_arena_e2e 44، test_check 2، test_golden_ownership 11،
test_ownership_regression 6، test_stress_pipeline 3-ignored — كلها خضراء).

**مقياس الصمت:** عقد D4 = لا مسار يُسقط قيمة/جملة بصمت: فحص E20016 لكل اسم بلا قيمة
مخزنة، واختبار الهوية يثبت أن الحجم المُقيَّم يتطابق حرفيًا مع الليترال.

**الحدود (تُفتح لاحقًا):** الأقواس التعبيرية `(ن + م) * 2` (D3 limit، بانتظار RFC).
الترتيب التصريحي قاعدة صارمة: الاستخدام قبل التعريف = E20016.

---

## 11. D5 — تمييزات التعداد عبر المحرك الوحيد (T7 → GREEN، T8 → GREEN)

> D5 أنهى آخر فشلَين: تمييز `نوع لون { أحمر = 1+1, أزرق = 2 }` أصبح قيمًا **مُقيَّمة
> حقيقية** ([2,2]) بدلًا من الفهرس الصامت [0,1]، والتمييز غير الصالح (`أحمر = ن()`)
> أصبح **تشخيصًا رسميًا E20013** بدلًا من صمت إلى 0. لا evaluator جديد، لا تغيير
> MIR — التمييز يمر بنفس الخط D2–D4: `تعبير → ConstExpr → const_eval::evaluate`.

| المكوّن | الموقع | الحالة |
|---------|--------|--------|
| **نقل التعبير عبر المراحل** (الجذر): كان `convert.rs` يُسقط `EnumVariant.discriminant` (AST) ولا يُوصله إلى arena ⇒ semantic لا يرى التعبير إطلاقًا. أُضيف `discriminant: Option<NodeId>` إلى `Node::EnumVariant` + تحويل `v.discriminant` في `convert_stmt` | `src/ast_arena.rs` + `src/convert.rs` | ✅ |
| **التقييم** في `visit_enum_declaration`: explicit → `const_expr_from_node` + `evaluate(&expr, &const_environment())` — نفس المحرك والبيئة تمامًا (قيم ثوابت سابقة، ترتيب تصريحي)؛ implicit → prev + 1 (مطابق للمحرك المرجعي، لا الفهرس) | `src/semantic_arena.rs` (~3036) | ✅ |
| **الفشل** → `emit_const_error(err, Some(disc_node))` (E20013..E20017 دقيقة)؛ لا fallback إلى 0 ولا قيمة غير عددية (Bool/Str → E20013) | `src/semantic_arena.rs` | ✅ |
| اختبارات T7/T8 (GREEN) + D5 (5) | `test_c2_t7`, `test_c2_t8`, `test_c2_d5_discriminant_uses_constant`, `_implicit_follow`, `_overflow`, `_division_by_zero`, `_forward_const` | ✅ |

**عقبة مُكتشفة أثناء التنفيذ (مثبتة):** عقدة T8 كانت `أحمر = دالة()` — لكن `دالة`
هي **الكلمة المفتاحية** `Token::Function` (لا `Identifier`)، فكانت تُفسَّر كدالة حرفية
ناقصة وتفشل في الـ parser (خطأ `نتوقع LBrace`) قبل أن تصل إلى const-eval إطلاقًا.
التصحيح: استدعاء حقيقي `أحمر = ن()` (بعد تعريف `دالة ن()`)، فيصدر E20013 فعليًا من
المحرك. وثِّق في تعليق الاختبار حتى لا يتكرر الالتباس.

**القياس بعد D5 (كامل، EXIT=0):** `cargo test --locked` = **1211 passed / 0 failed
/ 7 ignored** — **صفر فشل في كامل المجموعة لأول مرة** (C2 كامل الخضراء). 1211 = أساس
1204 + D5(7): T7/T8 تحولا إلى GREEN (+2) + اختبارات D5 الجديدة (5). كل الـ integration
خضراء: fuzz مليون-برنامج 687s، self-host، stress، golden، ownership، lang_validation.

**parity: 5/5** — دون تغيير. **regressions: 0** (العدد الإجمالي نفسه، لا فشل جديد).

**الحدود (تُفتح خارج C2):** لا duplicate-discriminant detection (T7 يتطلب [2,2] صحيحًا
— التكرار مقصود في العقد)؛ لا سلبي `-1` (بلا unary في const)؛ لا `const fn`؛ لا layout
optimization. قيم enum في `ثابت` (`ثابت x = يوم.السبت`) خارج نطاق C2.

---

## 12. الحالة النهائية لـ C2 — الجدول الكامل

| البند | الحالة |
|-------|--------|
| T1 Regression | ✅ GREEN |
| D6 Diagnostic Contract | ✅ GREEN |
| D1 const declaration | ✅ GREEN |
| D2 const evaluation | ✅ GREEN |
| D3 array expression sizes | ✅ GREEN |
| D4 named constants in sizes | ✅ GREEN |
| D5 enum discriminants | ✅ GREEN |
| T2..T8 | ✅ كلها GREEN (1211/0/7) |

**ما تبقى قبل إغلاق C2:** `cargo test --locked` (تم، EXIT=0)؛ parity (5/5، تم)؛
golden/fuzz/stress/self-host (تم)؛ `certify --fast` و `certify --release`؛ تحديث
RFC/baseline/ROADMAP؛ commit جراحي + tag لـC2. القاعدة الحاكمة: لا مسار في const-eval
يُسقط قيمة/جملة/تشخيصًا بصمت.

---

*وثيقة خط الأساس هذه نفسها تُراجع عند إغلاق C2 للتأكد من عدم انحدار أي بند.*
