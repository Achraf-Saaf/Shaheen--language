# R4.0 — Gap Analysis & RFC (مرحلة R4 — تحليل الفجوات)

**Status:** CLOSED / ACCEPTED (2026-08-14) — تجميد R4 ساري، لا تنفيذ إضافي باسم R4.
**R4-FINAL (2026-08-15):** شهادة الـ Ownership — جميع الفجوات CLOSED (راجع §0.3)؛
لا R9 الآن؛ التغيير الدلالي القادم عبر RFC/ADR جديد فقط.
**تسوية الجرد (2026-08-15):** راجع §0.2 — الأرقام الفعلية الحالية تجاوزت صورة §1.1 القديمة؛
R5/R6 خضراء، R7.1 أُغلق كـ NOT A BUG، وR8 (اشتقاق Copy للتعدادات، §3.9) أُغلق منفّذًا.
**Baseline:** `docs/compiler/r3-b-final-report.md` (معتمد رسمياً — 2026-08-12)
**السلطة الحاكمة:** قناة واحدة إلزامية لكل ميزة R4:
`Place → AccessKind → Location → active_borrows → liveness`.
ممنوع إعادة إدخال: `is_borrowed` كـ state، تتبّع باسم المتغير، تعديل مباشر على `active_borrows`،
kill-at-first-use، أو `Location` وهمي.
**الملفات المحمية:** `src/ownership.rs` و`src/ownership_pass.rs` لا تُلمس قبل اعتماد RFC.
**العقد المرجعي:** `spec/04_ownership.md` + `spec/04_ownership_freeze.md` (مجمّدان 2026-08-07 —
أي سلوك للمترجم يخالف هذا العقد = **فشل اعتماد (certification failure)**).

---

## 0. ملخص تنفيذي

بعد إغلاق R3-B (Place / Borrow registration / Access pipeline / Liveness)، بقي **19 اختباراً
فاشلاً** موزّعة على 5 مجموعات. التحليل أدناه (بأدلة تشخيص فعلية، 2026-08-13) يختصرها في **7 فجوات
جذرية** (R1–R7). **كلها تصنيف A (correctness)** — أي مخالفة للعقد المجمّد، لا قرارات دلالية مفتوحة.

| # | الفجوة | الاختبارات المتأثرة | التصنيف |
|---|--------|--------------------|---------|
| R1 | return double-visit (F-OWN-002) | 6 | **A** — يرفض برنامجاً صحيحاً |
| R2 | `&م` لا يُرمَّز كاستعارة متغيرة (F-OWN-001) | 6 | **A** — يقبل برنامجاً غير آمن |
| R3 | بنى من حقول Copy لا تُستنتج Copy (مخالفة §3.8) | 1 | **A** — يرفض برنامجاً صحيحاً |
| R4-A | أذرع الفروع المرفوعة تُزار بعد خروج النطاق (scope-hoisting) | — | **مُفنَّدة** — صياغة اختبارات غير صالحة (انظر §2 R4-A) |
| R4-B | أنماط طابق المنشئات `تعداد::متغير(روابط)` غير محلَّلة (فجوة واجهة أمامية) | 2 | **A** — يرفض برنامجاً صحيحاً (مخالفة SPEC-023) |
| R5 | إرجاع مرجع إلى متغير محلي غير مكتشف | 3 | **A** — يقبل برنامجاً غير آمن |
| R6 | مرجع يهرب نطاقه / مخزّن في بُنية غير مكتشف | 2 | **A** — يقبل برنامجاً غير آمن |
| R7 | نقل شرطي (path-sensitive) عبر فروع `إذا/وإلا` غير محسوب | 1 | **A** — يرفض برنامجاً صحيحاً |

**خلاصة مهمة:** الفجوة المسماة سابقاً «R7 = دلالة نسخ `نص`» **غير صحيحة** — أُثبت بالاختبار
الضابط (variant بـ `عدد` Copy يفشل بنفس خطأ النطاق) وبالعقد المجمّد (spec §3.3): **`نص` نوع
نقل (Move) بقرار مجمّد، وليس قراراً مفتوحاً** (راجع §2.7 و§8 D-1). **إضافة 2026-08-14:** الفجوة
المسماة سابقاً «R4 = scope-hoisting» **مُفنَّدة بالكامل** — أخطاء «مُستخدم خارج نطاقه» كانت
انحرافات صياغة اختبارات (راجع §2 R4-A): `تعداد` (ليست كلمة رئيسة؛ الكلمة هي `نوع`) و`نتيجة`
(محجوزة كرمز Type) و`أو` (عامل منطقي Or؛ else هي `وإلا`). بعد تصحيح الصياغة: `parse_errors=0`
والملكية `VALID:true` لنمط `نتيجة` المطابق وللنسخة Copy — أي أن **R4-A ليست فجوة ملكية**. بدلاً
منها تُعرَّف فجوة واجهة أمامية حقيقية **R4-B**: أنماط الطابق `تعداد::متغير` / `تعداد::متغير(روابط)`
موجودة في AST/الدلالات/الـ self-host لكن `parse_match_pattern` لا تحلّلها (راجع §2 R4-B).
**R7 (نقل شرطي) فجوة ملكية مؤكدة حتى على صياغة صحيحة** (راجع §2 R7). المخاطرة الأمنية القصوى:
**R2/R5/R6** (المترجم يقبل برامج بها استعارات متغيرة متضاربة ومراجع متدلية).

**حالة التنفيذ 2026-08-14: R4-B وR7 منفّذان وخضراوان.**
- **R4-B:** `parse_match_pattern` (parser.rs:3171+) ينتج الآن `Pattern::EnumUnit`/`EnumTuple` لصيغ
  `Ident :: Ident` و`Ident :: Ident (روابط)` (ودعم `.`). البناء `cargo build --lib` نظيف.
- **R7:** `visit_conditional_expression` (ownership_pass.rs:613+) يحلّل كل فرع من لقطة pre-branch
  (`ctx.take_snapshot`/`restore_snapshot`) ثم يدمج النهايات (union للنقل، intersection للاستعارات) —
  بنفس نمط `semantic/mod.rs:5578-5603`. فرع `وإلا` والمسار غير المأخوذ (`before` عند غياب else)
  ضمن الدمج.
- **بوابة parse:** `run_ownership_pass` في لوائح الملكية تبطّل `valid` عند وجود `parser.errors()`
  — تمنع الـ false-green من الصياغات غير الصالحة (`تعداد`, `نتيجة`, `أو`).
- **القياس:** `ownership_r4_gates` **15/15** (10 سابقة + 5 جديدة: `enum_match_constructor_pattern_valid`,
  `enum_match_tuple_pattern_valid`, `if_else_conditional_move_valid`, `nested_branch_move_valid`,
  `if_else_conditional_move_use_after_invalid`) · `--lib` **1225/0** · r3b 18 · r3b6 21 · ownership_tests 8 ·
  borrow 5 · move 3 · stress 18 · type_safety 32 · audit_independent 1 · test_golden_ownership 11.
  كما صُحِّحت صياغات `stress_complex_if_else_ownership` (`أو`→`وإلا`)، `stress_match_with_complex_ownership`
  و`type_option_unwrap`/`type_result_unwrap` (`تعداد`→`نوع` + `::`) فصارت خضراء بصدق بدل false-green.

**مراجعة الـ Invariant (2026-08-14، قبل الإغلاق النهائي):** وُثِّق المعنى الدقيق لـ
`MoveState`/`BorrowState` في `docs/compiler/r4-invariant-branch-merge.md`:
- `moved_variables` عند الدمج = **may-dead** (متوفّى على أي مسار) ⇒ الدمج union —
  الجهة المُحافِظة لفحص use-after-move (سلوك rustc نفسه، تُثبّته بوابة
  `if_else_conditional_move_use_after_invalid`).
- `active_borrows` عند الدمج = **must-live** (نشطة على كل المسارات) ⇒ الدمج
  intersection — لا يُعتمد على استعارة حيّة على مسار واحد فقط.
- الاتجاهان مختلفان لأن السؤالين مختلفان: «هل استخدامه غير آمن؟» (union) مقابل
  «هل نعتمد على حيّزها؟» (intersection). التنفيذ يطابق الثوابت (§6 في الوثيقة)؛
  القيود المعروفة موثقة (§7) كـ follow-up لعمل CFG مستقبلي — لا مانعة لإغلاق R4.

---

## 0.1 إغلاق R4 — CLOSED / ACCEPTED (2026-08-14) 🔒

| المكوّن | الحالة |
|---------|--------|
| R4-B — أنماط منشئات الطابق | ✅ منفَّذ |
| R7 — النقل الشرطي path-sensitive | ✅ منفَّذ |
| Invariant دمج الحركة (may-dead ⇒ union) | ✅ موثق |
| Invariant دمج الاستعارة (must-live ⇒ intersection) | ✅ موثق |
| بوابة parser.errors() | ✅ |
| قياس R3-B / R3-B.6 | ✅ 18/18 · 21/21 |
| `--lib` | ✅ 1225/1225 |
| R4 gates | ✅ 15/15 |
| تحذيرات البناء | ✅ لم تتغير (42، خط الأساس) |

**قرار التجميد (freeze):**
- **تجميد التنفيذ:** لا مزيد من التعديلات على R4 إلا bug حقيقي جديد يكسر invariant
  أو regression — لا تُعالج limitations جديدة تحت اسم R4.
- **تجميد الثوابت:** `docs/compiler/r4-invariant-branch-merge.md` مرجع ثابت؛ أي تغيير
  في union/intersection يتطلب RFC جديدًا.
- **تجميد القياس:** الأرقام أعلاه خط أساس رسمي غير قابل للانخفاض.

**الأولوية التالية (موافقة 2026-08-14):** R5/R6 (سلامة — مراجع متدلية) ← R2 (`&م`) ←
R1/R3 (false positive). يُحافظ على D-3 الرسمي كأساس معماري؛ الترتيب الجديد يعكس
جهة الخطورة (false negative أولًا).
**حالة هذه الأولوية (2026-08-15):** **منجزة بالكامل** — R5/R6/R2/R1/R3/R7/R7.1/R8 كلها
CLOSED (انظر §0.3 — R4-FINAL Certification).

**تحديث 2026-08-15:** R5/R6 **تحقّقا خضراوين** في الشجرة الحالية (انظر §0.2) — أُزيلا من
قائمة العمل المفتوحة. الفشل الوحيد كان `edge_use_after_move_in_match`، وقد أُعيد تصنيفه
(الاسم الجديد `edge_match_scrutinee_read_valid`) — راجع §2 و§0.2. **R8** (اشتقاق Copy
للتعدادات، §3.9) اكتُشف أثناء التسوية وأُغلق منفّذًا في هذه الجولة (انظر §2 R8).

---

## 0.2 تسوية الجرد والتحقق الحالي — Reconciliation (2026-08-15)

> **سبب هذا القسم:** صورة §1.1 القديمة (2026-08-13) سابقة لتنفيذ R4-B/R7 وفحوصات R5/R6،
> فأصبحت **جردًا تاريخيًا لا يعكس الواقع**. أي مراجع مستقبلي للـ RFC يجب أن يقرأ §0.2 أولًا.

### 0.2.1 خط الأساس التاريخي (Historical baseline — 2026-08-13)

| المجموعة | النتيجة آنذاك | الفاشلة (قائمة 2026-08-13) |
|----------|--------------|-----------------------------|
| `ownership_type_safety` | **29/3** | `type_generic_function`, `type_result_unwrap`, `type_trait_bounds_copy` |
| `ownership_edge_cases` | **23/9** | `edge_dangling_reference_from_function`, `edge_borrow_mut_then_mut`, `edge_borrow_while_mutable`, `edge_borrow_shared_then_mut`, `edge_borrow_mut_then_shared`, `edge_copy_type_in_struct`, `edge_dangling_reference_in_struct`, `edge_return_borrow_invalid`, `edge_return_move` |
| `ownership_memory_safety` | **26/2** | `memory_dangling_reference_scope`, `memory_dangling_reference_return` |
| `ownership_stress_tests` | **15/3** | `stress_borrow_conflict_complex`, `stress_function_return_with_ownership`, `stress_complex_if_else_ownership` |
| `ownership_concurrency` | **26/2** | `concurrency_data_race_prevention_two_mutable`, `concurrency_return_send` |

المجموع آنذاك: **19 فشلًا** (المرجع: §1.1).

### 0.2.2 التحقق الحالي (Current verification — 2026-08-15، تشغيل فعلي)

| المجموعة | الحالة الآن | ملاحظات |
|----------|------------|---------|
| `ownership_type_safety` | **32/32** | ✅ |
| `ownership_edge_cases` | **32/32** | ✅ `edge_use_after_move_in_match` أُعيد تصنيفه كـ NOT A BUG (R7.1) بالاسم الجديد `edge_match_scrutinee_read_valid` |
| `ownership_memory_safety` | **28/28** | ✅ |
| `ownership_stress_tests` | **18/18** | ✅ |
| `ownership_concurrency` | **28/28** | ✅ |
| `ownership_r4_gates` | **15/15** | ✅ |
| `ownership_r3b` / `ownership_r3b6` | 18/18 · 21/21 | ✅ |
| `ownership_r8_gates` | **4/4** | ✅ (بند جديد §2 R8) |
| `cargo test --lib` | 1225/1225 | ✅ |

### 0.2.3 فجوات مُغلقة بالتحقق (Closed gaps)

| الفجوة | الإثبات في الشجرة الحالية |
|--------|--------------------------|
| **R5 — إرجاع مرجع لمحلي** | `visit_return_statement` فحص `target_scope > function_scope` (ownership_pass.rs:1038-1057)؛ بوابات `return_local_ref_invalid` (INVALID) و`return_ref_param_valid` (VALID) خضراء؛ `edge_dangling_reference_from_function`, `edge_return_borrow_invalid`, `memory_dangling_reference_return` خضراء |
| **R6 — مرجع يهرب النطاق / مخزّن في بُنية** | فحص عند `exit_scope` (ownership_pass.rs:167-198) + تتبّع `&ت` داخل StructLiteral (:777,:838) + `check_dangling_use` (:470)؛ بوابات `ref_holder_scope_exit`, `struct_ref_escape_scope` (INVALID) خضراء؛ `edge_dangling_reference_in_struct`, `memory_dangling_reference_scope` خضراء |
| **R1** (return double-visit) | بوابات `return_copy_identifier`, `return_generic_param_identifier` خضراء؛ `edge_return_move` أخضر |
| **R3** (Copy للبنى) | اشتقاق Struct-if-all-copy (semantic_arena.rs:916-922)؛ `edge_copy_type_in_struct` أخضر |
| **R2** (`&م`) | بوابات `mut_borrow_short_conflict`, `mut_borrow_short_then_mutate` خضراء؛ كل اختبارات `&م` الثمانية خضراء |

### 0.2.4 الفجوة المتبقية (Remaining gaps — بعد حسم R7.1)

| البند | الحالة |
|-------|--------|
| `edge_match_scrutinee_read_valid` (سابقًا `edge_use_after_move_in_match`) | **R7.1 = NOT A BUG (مُغلق)** — الـ match قراءة؛ أُعيد تصنيفه (انظر §2 R7.1) |
| **R8 — اشتقاق Copy للتعدادات** (§3.9) | **مُغلق ✅** — منفّذ وخضراوٍ (انظر §2 R8) |

### 0.2.5 اكتشاف أثناء التسوية (لم يكن في جرد 2026-08-13)

- **اشتقاق Copy للتعدادات غير منفّذ:** `semantic_arena.rs:923-930` — التعدادات تقع دائمًا في
  `_ => move_type()` رغم أن العقد §3.9 ينص «Copy if all copy». أُسّس كبند **R8** (قسم §2) —
  فجوة حقيقية في عائلة R3، أُغلقت في هذه الجولة (2026-08-15، انظر §2 R8).

### 0.2.6 تتبّع ملفات الاختبار (Test fixtures)

- كانت `ownership_edge_cases/memory_safety/concurrency/stress_tests/type_safety.rs` **مستبعدة**
  من git عبر `.gitignore:87-91` بتعليق قديم (2026-08-13) يصف فشلها حينئذ. بعد التحقق الحالي
  أصبحت جزءًا من **الـ specification التنفيذية** (28-32/28-32 خضراء) — أُزيلت من `.gitignore`
  وسُجّلت (stage). `ownership_r3b/r3b6/r4_gates.rs` سُجّلت أيضًا (كانت غير متتبعة).
  `ownership_r8_gates.rs` (بوابات §2 R8) أُنشئت كملف جديد متتبع.
  ملفات `probe_*` بقيت غير متتبعة عمدًا (أدلة RFC، ليست بوابات).

### 0.3 R4-FINAL — شهادة الـ Ownership (Ownership Certification — 2026-08-15) 🔒

> **المرحلة:** توثيق وتثبيت لا تنفيذ. لا توجد فجوة ملكية مفتوحة بحسب الاختبارات الحالية؛
> **لا يُفتح R9 كعمل مصطنع** لوجود رقم في خطة قديمة. التغيير الدلالي التالي لا يتم إلا عبر RFC/ADR جديد.

**الحالة الإجمالية للفجوات (من 19 فشلًا في جرد 2026-08-13 إلى الصفر):**

| البند | التصنيف | الحالة |
|-------|---------|--------|
| R3-B — Access/Borrow State Machine | — | ✅ CLOSED (2026-08-12، baseline) |
| R4-B — أنماط منشئات الطابق | A (correctness) | ✅ CLOSED (2026-08-14) |
| R7 — النقل الشرطي path-sensitive | A | ✅ CLOSED (2026-08-14) |
| R5 — إرجاع مرجع لمحلي (dangling return) | A (unsound) | ✅ CLOSED (تحقّق 2026-08-15) |
| R6 — مرجع يهرب النطاق (dangling escape) | A (unsound) | ✅ CLOSED (تحقّق 2026-08-15) |
| R1 — return double-visit | A | ✅ CLOSED |
| R2 — `&م` استعارة متغيرة | A (unsound) | ✅ CLOSED |
| R3 — Copy للبنى (§3.8) | A | ✅ CLOSED |
| R7.1 — استهلاك الـ match | — | ✅ **NOT A BUG** — الـ match قراءة (عقد §4.2 + semantic + MIR) |
| R8 — اشتقاق Copy للتعدادات (§3.9) | A (false positive) | ✅ CLOSED (2026-08-15، correctness fix) |

**ختم نموذج الملكية (Ownership Model Seal):**

```
SHAHIN OWNERSHIP MODEL
        │
        ├── Move semantics       ✅
        ├── Copy semantics       ✅
        ├── Borrow semantics     ✅
        ├── Place tracking       ✅
        ├── Access checking      ✅
        ├── Borrow liveness      ✅
        ├── Branch merge         ✅
        ├── Dangling detection   ✅
        ├── Enum Copy            ✅
        └── rustc invariants     ✅
```

**الادعاء الدقيق (بلا مبالغة):** نموذج ملكية شاهين أصبح **متماسكًا ومختبرًا ضمن النموذج المعتمد**
(R3-B/R4 قناة `Place → AccessKind → Location → active_borrows → liveness` + الثوابت الموثقة)،
مع differential مع rustc حيث قررنا الاقتباس (r3-b-6: 21/21). **ليس** «ملكية كاملة مثل Rust»
ولا إثبات تكافؤ مع rustc على كل شيفرة — المحدوديات موثقة (§10 في r3-b-final-report.md).

**بوابات التثبيت النهائية (توقيع بتاريخ 2026-08-15، تشغيل فعلي):**

| البوابة | النتيجة |
|---------|---------|
| `cargo test --lib` | **1225 passed / 0 failed / 7 ignored** |
| `ownership_r4_gates` | **15/15** |
| `ownership_r8_gates` | **4/4** |
| `ownership_r3b` / `ownership_r3b6` | **18/18 · 21/21** |
| `ownership_type_safety` / `ownership_memory_safety` | **32/32 · 28/28** |
| `ownership_edge_cases` / `ownership_stress_tests` / `ownership_concurrency` | **32/32 · 18/18 · 28/28** |

**قرار التجميد (freeze — يُدوَّن هنا ليكون ملزمًا):**
- **تجميد التنفيذ:** لا مزيد من تعديلات الـ ownership semantics في الشجرة تحت أي اسم مرحلة.
- **قناة التغيير الوحيدة:** RFC/ADR جديد معتمد — ثم baseline للاختبارات قبل أي تعديل.
- **تجميد القياس:** أرقام بوابة التثبيت أعلاه خط أساس رسمي **غير قابل للانخفاض**؛ أي انحدار = bug.
- **الدقة اللفظية:** لا يُستخدم تعبير «Ownership كامل مثل Rust» في أي عرض أو توثيق خارجي؛
  الادعاء الرسمي هو سطر «الادعاء الدقيق» أعلاه.

---

## 1. Q1 — ما الذي ينقص بعد R3-B؟ (جرد الأدلة)

### 1.1 جرد الاختبارات (خط أساس تاريخي 2026-08-13 — راجع §0.2 للواقع الحالي)

> **تنبيه:** هذه الأرقام سابقة لتنفيذ R4-B/R7 وفحوصات R5/R6. الوضع الفعلي الآن في §0.2.2.

| المجموعة | النتيجة | الفاشلة |
|----------|---------|---------|
| `ownership_tests` | 8/8 | — |
| `ownership_borrow` | 5/5 | — |
| `ownership_move` | 3/3 | — |
| `ownership_r3b` | 18/18 | — |
| `ownership_r3b6` | 21/21 | — |
| `ownership_type_safety` | **29/3** | `type_generic_function`, `type_result_unwrap`, `type_trait_bounds_copy` |
| `ownership_edge_cases` | **23/9** | `edge_dangling_reference_from_function`, `edge_borrow_mut_then_mut`, `edge_borrow_while_mutable`, `edge_borrow_shared_then_mut`, `edge_borrow_mut_then_shared`, `edge_copy_type_in_struct`, `edge_dangling_reference_in_struct`, `edge_return_borrow_invalid`, `edge_return_move` |
| `ownership_memory_safety` | **26/2** | `memory_dangling_reference_scope`, `memory_dangling_reference_return` |
| `ownership_stress_tests` | **15/3** | `stress_borrow_conflict_complex`, `stress_function_return_with_ownership`, `stress_complex_if_else_ownership` |
| `ownership_concurrency` | **26/2** | `concurrency_data_race_prevention_two_mutable`, `concurrency_return_send` |

المجموع: **19 فشلاً** — وكلها فجوات تحليلية حقيقية (لا انحرافات تحويل/محرّك) كما يُثبت §2.

### 1.2 الفجوات البنيوية (مؤجَّلة عمداً — خارج النطاق، راجع §4)

- Region inference الكامل. · Two-phase borrows. · Polonius / NLL الكامل.
- Send/Sync + اشتقاق auto-traits. · تحقق عبر-إجرائي كامل لأعمار المرجع.

---

## 2. Q2 — ما هي المشاكل الفعلية؟ (الجذور مع الأدلة)

> كل التشخيصات التالية من تشغيل حقيقي (probe على نفس خط أنابيب الاختبارات)
> عبر `OwnershipPass::diagnostics()`، مع قراءة UTF-8 مباشرة.

### R1 — إرجاع المتغير يُقرأ مرتين (return double-visit) — F-OWN-002 ✅ مؤكد

**الكود:** `src/ownership_pass.rs:868-878`
```rust
fn visit_return_statement(&mut self, arena, _id, value) {
    if let Some(v) = value {
        if let Node::Identifier { name, .. } = arena.get(v) {
            self.resolve_and_move(arena, *name, 0xFFFF, v);   // (1) يُنقل المتغير
        }
        self.visit_node(arena, v);                              // (2) يُعادت قراءته!
    }
}
```
- (1) `resolve_and_move` يعلّم المتغير منقولاً، (2) `visit_node(v)` يمرّ على نفس عقدة المعرّف →
  `visit_identifier` → `resolve_and_use` → **UseAfterMove زائف**. لا guard `is_copy` (بخلاف
  `visit_call_expression` ~845 و`visit_let_statement` ~628).
- حتى الأنواع Copy تفشل لأن (1) ينقل بلا تمييز ثم (2) يقرأ منقولاً.

**التشخيص الفعلي:** `لا يمكن استخدام المتغير: UseAfterMove { variable: "ب", ... }`.
**الاختبارات (6):** `edge_return_move`, `type_generic_function`, `type_trait_bounds_copy`,
`stress_function_return_with_ownership`, `concurrency_return_send` + `edge_return_borrow_invalid`
(المرجع — انظر R5).

### R2 — `&م` لا يُرمَّز كاستعارة متغيرة — F-OWN-001 ✅ مؤكد (محرّك سليم؛ خلل واجهة أمامية)

**الكود:** `src/lexer.rs:753-838` (فرع `&`) + `src/token.rs:104-105` — `MutRef` يُنتَج فقط عند
تطابق كامل `&mut`/`&متحرك` (مع استرجاع الحالة عند عدم التطابق). `&م` وحده لا يطابق ⇒
`&م س` يُرمَّز `Ampersand + Identifier(م) + Identifier(س)`.

**الآلية الفعلية (مُثبتة ببروب token + AST + ownership، 2026-08-13، مصادر نظيفة `parse_errors=0`):**

| الحالة | المدخل | الشجرة الناتجة | `valid()` |
|--------|--------|---------------|-----------|
| G | `&متحرك س` ×2 | `Ref(mutable=true) → Ident(س)` ×2 | `false` — `BorrowConflict` ✅ |
| H | `&م س` ×2 | `Ref(mutable=false) → Ident(م)` ×2 + **`ExprStmt(س)`** ضالة | `true` ❌ خطأ سلبي |
| I | `&م س` ثم `س = 10` | `Ref(mutable=false) → Ident(م)` + استخدامات `س` | `true` ❌ خطأ سلبي |
| J | `&متحرك س` ثم `س = 10` | `Ref(mutable=true) → Ident(س)` ثم كتابة | `false` — `MutateWhileBorrowed` ✅ |

> **تصحيح للوصف السابق:** ليست «بلا استعارة إطلاقاً» — بل `&م` يُفسَّر **استعارة مشتركة من المتغير
> الخطأ** (`م` بدل `س`)، ويبقى `س` كعبارة تعبير ضالة (`ExprStmt`). كلاهما لا يمر عبر
> `borrow_mutable` على الهدف الصحيح ⇒ **لا يُسجَّل أي تعارض** ⇒ خطأ سلبي (قبول برنامج غير آمن).

**الاختبارات (6):** `edge_borrow_mut_then_mut`, `edge_borrow_mut_then_shared`,
`edge_borrow_shared_then_mut`, `edge_borrow_while_mutable`, `stress_borrow_conflict_complex`,
`concurrency_data_race_prevention_two_mutable` — كلها تتوقع `!valid()`. المحرك سليم؛ الخلل في
الواجهة الأمامية. الإصلاح في **Lexer فقط** (انظر D-2): `&م` متبوعاً بمسافة ثم معرّف =
الصيغة القصيرة لـ `&متحرك` ⇒ `MutRef + Ident(س)` ⇒ `Ref(mutable=true) → Ident(س)` تماماً كحالة G.

**حماية عدم التراجع (لا تتأثر بإصلاح الـ lexer):**
| المدخل | الرمز الحالي | بعده | الاختبارات التي تعتمد عليه (تمر اليوم) |
|--------|-------------|------|----------------------------------------|
| `&م س` (صيغة قصيرة) | `Amp + Ident(م)` + `Ident(س)` | `MutRef` + `Ident(س)` | 6 الفاشلة تنقلب ✅؛ و5 ناجحة (استعارة واحدة) تبقى VALID: `stress_borrow_chain_with_mutable`, `concurrency_data_race_prevention_mutable_borrow`, `memory_heap_corruption_prevention`, `memory_race_condition_prevention`, `ownership_type_safety` L421 |
| `&مصفوفة` / `&صفوفة` / `&مجمع…` | `Amp + Ident(كامل)` | دون تغيير (حرف معرّف بعد `م`) | `lib.rs` extern `&مصفوفة`, `parity.rs` `&مجمع_تشخيصات` |
| `&م.الحقل` | `Amp + Ident(م)` + `Dot` | دون تغيير (`م` متغير) | `parity.rs` `&م.المشخصات` |
| `&م;` / `&م)` / `&م,` | `Amp + Ident(م)` | دون تغيير (فاصل بعده) | عناوين متغير اسمه `م` |
| `&متحرك س` / `&mut س` | `MutRef` | دون تغيير | r3b/r3b6 (39) + audit_independent |

القاعدة المقترحة: بعد قراءة `&`، إذا كان التالي `م`: جرّب `متحرك` كاملاً أولاً؛ إن لم يطابق،
فحص الحرف التالي — إن كان **حرف بداية معرّف** ⇒ معرّف أطول (`مصفوفة`) ⇒ استرجاع إلى `Ampersand`؛
إن كان **مسافة ثم حرف بداية معرّف** ⇒ صيغة قصيرة `&م` ⇒ `MutRef` (مع استهلاك `م` فقط)؛ وإلا
(نقطة/فاصل/نهاية) ⇒ استرجاع إلى `Ampersand`. بذلك يلتزم قناة `Place → AccessKind → …` دون أي
تماس مع الملفين المحميين.

### R3 — بُنية من حقول Copy لا تُستنتج Copy ✅ مؤكد (مخالفة §3.8)

**العقد (spec §3.8):** «Struct — **Move if any field is move; Copy if all fields copy**».
**الكود:** `src/type_properties.rs:99-110` يسجّل الأوليات فقط؛ **لا اشتقاق Copy للبنى**.
`src/semantic_arena.rs:911-918`: البنى تقع في `_ =>` → move-only دائماً.

**الحالة:** `هيكل بيانات { حقل1: عدد حقل2: عدد }` + `متغير ب2 = ب;` → بُنيتي ⇒ move ⇒
`اطبع_عدد(ب.حقل1)` ⇒ **UseAfterMove زائف**.
**التشخيص:** `UseAfterMove { variable: "ب" }`.
**الاختبار:** `edge_copy_type_in_struct` (1).

### R4-A — «أذرع الفروع تُزار بعد خروج نطاق الدالة» — **مُفنَّدة (صياغة اختبارات، لا فجوة ملكية)**

> **قرار 2026-08-14:** يُغلق هذا البند **كفجوة ملكية** (خطأ سلبي/إيجابي زائف) ويعاد تصنيفه
> **انحراف صياغة اختبارات** (parse artifact). الأدلة أدناه.

**الادعاء السابق:** في `convert_program` تُنزَّل البنية الشرطية بحيث يُرفع ذراع else/الذراع
الثاني كعبارة على مستوى البرنامج تُزار بعد إغلاق نطاق الدالة، فتصدر «مُستخدم خارج نطاقه».

**الأدلة المضادة (probe 2026-08-14، صياغة مُصحَّحة `parse_errors=0`):**

| الحالة | الصياغة (ما قبل) | الصياغة المصححة | `parse_errors` | `valid()` |
|--------|------------------|-----------------|----------------|-----------|
| `type_result_unwrap` | `تعداد نتيجة<ت,خ> {...}` + متغير اسمه `نتيجة` + `نتيجة.نجح` | `نوع نتيجة_ق<ت,خ>` + متغير `ن` + `نتيجة_ق::نجح(5)` + نمط `_` | 0 | **true** |
| `stress_complex_if_else_ownership` | `أو` كـ else + `تعداد` | `وإلا` كـ else | 0 | — (R7 هو الخطأ المتبقي) |
| اختبار ضابط Copy | `أو` كـ else | `وإلا` + `عدد` (Copy) | 0 | **true** |

**أسباب الفشل الحقيقية في الاختبارات القديمة:**
1. `تعداد` **ليست** كلمة رئيسة في الـ lexer (lexer.rs:306-390؛ كلمة التعداد هي `نوع`
   lexer.rs:359-360، token.rs:158، parser.rs:2051) — فكان `تعداد نتيجة<ت,خ>` عقدة تخطيط خاطئة.
2. `نتيجة` **محجوزة**: `Token::Type("نتيجة")` (lexer.rs:419) — فلا يصح كونها اسم تعداد/متغير.
3. `أو` هي العامل المنطقي **Or** (lexer.rs:322-324؛ else هي `وإلا`/`والا`/`غير` وفق SPEC-003) —
   فكان «else» عقدة `Or` تُحلّ كتعبير داخل جملة، فتُصدر أخطاء parse وبنية شجرية مشوهة.
4. أنماط المنشئات في أذرع `طابق` (`نتيجة.نجح(ع)`) لم تكن قابلة للتحليل أصلاً (انظر R4-B).

**النتيجة:** «المتغير مُستخدم خارج نطاقه (scope N)» كان **تأثيراً جانبياً للشجرة المشوهة**
بسبب الصياغة غير الصالحة، لا خللاً في ترتيب الزيارة. تبقّى في تلك الاختبارات بعد تصحيح الصياغة
أخطاء `UseAfterMove` حقيقية تُعزى إلى **R7** (نقل شرطي).

### R4-B — أنماط طابق المنشئات `تعداد::متغير` / `تعداد::متغير(روابط)` غير محلَّلة — **فجوة واجهة أمامية** ✅ مؤكد

**العقد (SPEC-023، FEATURE_REGISTRY.md:444-459، Certified):** نحو اللوائح (grammar) يضم
«enum patterns» في أذرع `طابق`. كما أن **أشجار الأنماط موجودة بالفعل** في البنية الداخلية:

- `ast.rs:2276-2277`: `Pattern::EnumUnit { enum_name, variant }`,
  `Pattern::EnumTuple { enum_name, variant, bindings }`.
- `semantic/mod.rs:6472-6532`: التحقق الدلالي الكامل (مطابقة نوع التعداد، عدد الحقول، ربط
  أنواع الحقول بالأسماء) — **يعمل اليوم لو وصل النمط إليه**.
- `convert.rs:761-769`: تحويل `EnumUnit`/`EnumTuple` إلى `Node::PatternEnum`.
- `compiler/combined_self_host.sha:1419-1441`: المترجم المستضيف ذاتياً يحلل `Enum::Variant` و
  `Enum::Variant(a, b)` (نوعا العقد 5 و6).

**الفجوة:** `parse_match_pattern` (parser.rs:3171-3192) يحلل فقط
Number/Identifier/bool/wildcard. عند `خيار.ب(ع) => {...}` يعيد `Binding("خيار")` ثم يفشل
المتصل عند توقع `=>` (يجد `.`)، فيسجّل parse error وينكسر الذراع.

**التشخيص الفعلي (probe):** `STRESS_MATCH_PASSING` (نمط منشئ، اختبار سليم) → 5 parse errors.
**الاختبارات المتأثرة:** أنماط التعداد في `type_result_unwrap` (R4-A سابقاً) وأي ذراع
`طابق` يستخدم `Enum::Variant(bindings)` (مثل `نتيجة.نجح(ع)`).

**الإصلاح (في Parser فقط، لا مساس بالملفين المحميين):** تمديد `parse_match_pattern` بحيث
يتعرف على `Ident :: Ident` و`Ident :: Ident ( bindings )` و`Ident . Ident` (التوافق مع الصيغتين)
ويُنتج `Pattern::EnumUnit` / `Pattern::EnumTuple` (انظر §8 D-4).

**حالة 2026-08-14: منفَّذ.** `STRESS_MATCH_PASSING` (نمط منشئ) بعد الإصلاح:
`parse_errors=0`، و`stress_match_with_complex_ownership` / `type_option_unwrap` / `type_result_unwrap`
(المصحَّحة إلى `نوع` + `::`) خضراء **بحق** بدل false-green (بوابة `parser.errors()` تمنع الصيغ
غير الصالحة من المرور).

### R5 — إرجاع مرجع إلى متغير محلي غير مكتشف ✅ (نمط مؤكد)

**الاختبارات:** `edge_dangling_reference_from_function`, `edge_return_borrow_invalid`,
`memory_dangling_reference_return` — تتوقع `!valid()` (إرجاع `&س` لمحلي يجب أن يُرفض) لكن الـ pass
يعيد `true`. `visit_return_statement` لا يحتوي أي فحص «المرجع المُرجَع يهرب نطاق الدالة».

### R6 — مرجع يهرب نطاقه أو مخزَّن في بُنية غير مكتشف ✅ (نمط مؤكد)

**الاختبارات:** `memory_dangling_reference_scope`, `edge_dangling_reference_in_struct`.
- `ref_holders` يُسجَّل فقط للربط المباشر `متغير ب = &أ` (ownership_pass.rs:657-667,700-713)؛
  **المرجع داخل StructLiteral أو وسيط دالة غير متتبَّع**، ولا يُستدعى فحص الخروج من كل الحالات.
- المحرك يملك الأدوات: `would_create_dangling_ref` (ownership.rs:1022-1030)،
  `check_dangling_reference` (~2184)، `check_dangling_on_scope_exit` (~2243) — المسار
  `OwnershipPass` لا يستخدمها على مسار الخروج/الإدراج الكامل.

### R7 — نقل شرطي (path-sensitive) عبر فروع `إذا/وإلا` غير محسوب ✅ مؤكد (صياغة صحيحة)

**الآلية:** الـ pass يزور if-branch ثم else-branch **بشكل خطّي متتابع** داخل نطاق واحد
(`ownership_pass.rs:613-637` — بلا `restore`/`merge`)؛ النقل في فرع يُسمم المتغير بصورة دائمة،
فلا يُسمح باستخدامه في الفرع الشقيق ولا بعد الدمج — بينما حساسية المسار تقتضي: النقل في فرع
واحد لا يُبطل المتغير في الفرع الآخر، وعند مفترق الدمج يبقى المتغير منقولاً فقط إذا نُقل في
**كل** الفروع (intersection).

**الأدلة (probe 2026-08-14، صياغة مُصحَّحة `وإلا`، `parse_errors=0`):**
- `STRESS_FIXED_ELSE` (`متغير س="نص"` + `إذا صحيح { ص=س } وإلا { ك=س }` متداخلة): `valid=false`،
  **4× `UseAfterMove` (`ص`,`ص`,`س`,`س`)** — النقل في if يُسمم else رغم أن المسارين منفصلان.
  التشخيص حقيقي حتى على صياغة سليمة (لا علاقة له بصياغة الاختبارات).
- `STRESS_FIXED_ELSE_COPY` (نفس البنية بنوع `عدد` Copy): `valid=true` — يؤكد أن التمييز
  Copy/Move سليم وأن الفشل خاص بالحركة بين الفروع.
- **تصحيح للرومة السابقة:** كان يُزعم أن نسخة Copy تفشل «بنفس خطأ النطاق» — هذا **غير صحيح**
  على الصياغة المصححة؛ فشل نسخة Copy القديم كان parse artifact (R4-A).

**الاختبار:** `stress_complex_if_else_ownership` (بعد تصحيح `أو`→`وإلا`) يتطلب إصلاح R7.

**الإصلاح (2026-08-14، منفَّذ):** `visit_conditional_expression` (ownership_pass.rs:613+) يحلّل
**كل فرع من لقطة pre-branch** (`ctx.take_snapshot`/`restore_snapshot`) ثم يدمج نهايات الفروع
(union للنقل، intersection للاستعارات)؛ عند غياب `وإلا` يدخل المسار غير المأخوذ (pre-state) ضمن
الدمج. الفروع المتداخلة تعمل تلقائياً لأن كل `إذا` مستقل. بعد الإصلاح:
- `if_else_conditional_move_valid` / `nested_branch_move_valid`: GREEN (نقل في فرع لا يُسمم شقيقه).
- `if_else_conditional_move_use_after_invalid`: INVALID (متحرك في كل الفرعين يُستخدم بعد `إذا`
  = UseAfterMove) — السلوك المحافظ محفوظ.
- `stress_complex_if_else_ownership` (مُصحَّح `وإلا`): GREEN.

> **تصحيح للتصنيف السابق:** كان يُنسب هذا الفشل إلى «دلالة نسخ `نص`». الأدلة أعلاه تُسقط ذلك:
> (أ) اختبار ضابط بنوع Copy `valid=true` على صياغة صحيحة، (ب) العقد المجمّد يحدد `نص` كـ Move
> (spec §3.3)، (ج) يوجد نسخ صريح فقط عبر `نص_نسخ` في stdlib، (د) تغيير `نص` إلى Copy
> سيكسر 3+ اختبارات ناجحة صرّحت بالدلالة Move (راجع §8 D-1).

### R7.1 — استهلاك الـ match — **CLOSED: NOT A BUG ✅ (2026-08-15)**

> **البند المُغلق:** R7.1 أُغلق **كعدم وجود خلل** — لا يُعاد فتحه كـ bug، ولا يُنفَّذ أي
> استهلاك للـ scrutinee.

**الاختبار:** `edge_use_after_move_in_match` (سابقًا، ownership_edge_cases.rs:167-189) —
`طابق س` مرتين على `خيار::ب(5)`، كان يتوقع `!valid()`.

**سلسلة الأدلة (تُثبت أن الـ match قراءة، لا استهلاك):**

```
Shahin Contract §4.2  →  Move contexts: arguments, return, fields, arrays, assignment
                                                          └── match غير موجودة
        │
        ▼
Semantic analysis (semantic/mod.rs:6294)  →  analyze_expression بلا Move
        │
        ▼
MIR (arena_to_mir.rs:2950-2960)  →  Operand::Copy   ← سلوك وقت التشغيل الفعلي = Read
```

| # | الدليل | الموقع |
|---|--------|--------|
| 1 | العقد §4.2 لا يعدد الـ match كسياق نقل (§4.1: assignment/arguments فقط) | spec/04_ownership.md §4.1-4.2 |
| 2 | `analyze_match_expression` → `analyze_expression(expr.expression)` بلا نقل | semantic/mod.rs:6294-6297 |
| 3 | `lower_match_expression` → `Operand::Copy` (لا `Move`) | arena_to_mir.rs:2950-2960 |
| 4 | `visit_match_expression` يزور الـ discriminant كقراءة | ownership_pass.rs:594-600 |

**القرار الرسمي (2026-08-15):**
- القاعدة الحالية في Shahin: **`طابق` على الـ scrutinee = Read، وليس Move context**.
- لا تعديل `visit_match_expression` (لا `mark_moved(scrutinee)`) — ذلك سيخلق دلالات جديدة غير معتمدة.
- لا تحويل `Operand::Copy` إلى `Operand::Move` في خلفية الـ MIR.
- `edge_use_after_move_in_match` **لن يُحوَّل إلى RED يفرض Move semantics** — أُعيد تصنيفه
  كتوقّع غير صالح (الاسم الجديد `edge_match_scrutinee_read_valid`، يتوقع VALID، §2 R8 بند التصنيف).
- **تسلسل السلطة (لا عكس):** 1) Shahin frozen spec ← 2) Shahin semantic contract ←
  3) Shahin MIR behavior ← 4) tests ← 5) rustc comparison. Rust **ليس** سلطةً على Shahin.

**التفريع الإداري:** R7.1 بند مستقل ولم يُفتح R7 مرة أخرى. الوضع: R3-B/R4/R5/R6/R7/R7.1 = CLOSED.

### R8 — اشتقاق Copy للتعدادات (Enum Copy Derivation) — **بند جديد (2026-08-15)**

> **العقد:** spec/04_ownership.md §3.9: Enum — «Move if any variant move; Copy if all copy».

**الفجوة:** `semantic_arena.rs:923-930` — التعدادات تقع في `_ => move_type()` دائمًا؛
لا اشتقاق Copy لها. بخلاف البنى (§3.8، منفّذة عند semantic_arena.rs:916-922)، التعدادات
move-only مهما كانت حمولاتها.

**الأثر:** تعداد كل حمولاته Copy (مثل `نوع خيار { ب(عدد) }`) يُعامَل كـ Move ⇒ نقل زائف
عند `متغير س2 = س` ⇒ UseAfterMove زائف — **false positive (رفض برنامج صحيح)**, تصنيف A،
عائلة R3.

**القاعدة الصحيحة (من العقد، لا من Rust):**
```
Copy(Enum) = Copy(discriminant + كل حمولات المتغيرات)
  - كل الحمولات Copy  ⇒ Copy
  - أي حمولة Move (نص…) ⇒ Move  (لا Copy تلقائي)
```

**قبل أي كود — Probes (RED/CONTROL، 4 اختبارات):**
1. `نوع خيار { ب(عدد) }` — كل الحمولات Copy ⇒ يجب أن يكون **Copy** (استخدام بعد نسخ = VALID).
2. `نوع خيار { ب(نص) }` — حمولة Move ⇒ يجب أن يكون **Move** (استخدام بعد نقل = INVALID).
3. `نوع خيار { أ(عدد) ب(نص) }` — مختلط ⇒ **Move** (INVALID).
4. استخدام فعلي يؤكد أن الاشتقاق يؤثر على فحص الملكية (ليس metadata فقط).

**قيود:** لا يُدَّعى أن «كل enum Copy» — القاعدة مشروطة بالحمولات حسب §3.9. الحالة الحالية:
البنى Copy-اشتقاق ✅، التعدادات ❌.

**التنفيذ والإغلاق (2026-08-15):**
1. **اشتقاق Copy** — ذراع `ArenaTypeKind::Enum(_, variants)` في
   `type_properties_for_kind` (semantic_arena.rs:923-935، بعد ذراع Struct مباشرة):
   `Copy(Enum)` ⟺ كل حمولة متغير في `variants[].fields[].1` هي Copy؛ غير ذلك `move_type()`
   (التحفظ: الأنواع غير المحلولة = move). المميّز (discriminant) عدد صحيح دائمًا Copy.
2. **وصل نوع المنشئ** — `visit_method_call` (المسار D، semantic_arena.rs:4070-4081):
   `نوع::متغير(args)` كان ينهي عند `Unknown` (لم تُعرَّف المنشئات قبل R8). الآن: إذا كان
   `object` معرفًا لنوع مُسجّل في `named_types` هو `Enum(..)` واسم `method` مطابق لأحد
   متغيراته، يُسجَّل نوع التعبير = نوع التعداد نفسه — فتصل خصائص §3.9 إلى فحص الملكية
   (بدون هذا كان الـ pass يقرأ `Unknown` = Move دائمًا رغم اشتقاق Copy).
3. **النفي (controls) لم يتغيّر:** التعداد بحمولة `نص` أو مختلط يبقى Move — البوابات
   `enum_move_payload_is_move`, `enum_mixed_is_move` INVALID كما كانت.
4. **البوابات:** `tests/ownership_r8_gates.rs` — 4/4 خضراء:
   `enum_all_copy_is_copy` (VALID)، `enum_copy_affects_ownership_checking` (VALID)،
   `enum_move_payload_is_move` (INVALID)، `enum_mixed_is_move` (INVALID).
5. **لا انحدار:** `ownership_edge_cases` 32/32، كل مجموعات الملكية خضراء،
   `cargo test --lib` 1225/1225. ملاحظة: `visit_match_expression` لم يُمسّ (R7.1)؛
   التأثير على الفحص جاء حصريًا عبر `type_prop_map` و`node_type_ids`.

---

## 3. Q3 — ما الذي يستحق سلوكاً مستلهماً من rustc؟

| الفجوة | سلوك rustc | كيف يُلهم R4 |
|--------|-----------|--------------|
| R1 | إرجاع متغير بقيمة = نقل واحد، لا إعادة قراءة | `ارجع ب` حركة واحدة (غير-Copy) أو استخدام (Copy)، بلا `visit_node` ثانٍ |
| R2 | `&mut` رمز واحد في الـ lexer | `&م` مرجع متغير موحّد يمر عبر قناة Place→Borrow |
| R3 | اشتقاق Copy لبنى كل حقولها Copy | مطابقة العقد §3.8 حرفياً |
| R8 | اشتقاق Copy للتعدادات: Copy ⟺ كل حمولات المتغيرات Copy (كما في rustc derive(Clone+Copy)) | مطابقة العقد §3.9 حرفياً — ذراع `Enum` في `type_properties_for_kind` + المسار D في `visit_method_call` (منفّذ 2026-08-15) |
| R4-B | أنماط التعداد في اللوائح: `Enum::Variant` / `Enum::Variant(a, b)` | `parse_match_pattern` يُنتج `Pattern::EnumUnit`/`EnumTuple` تماماً كما في الـ self-host (compiler/combined_self_host.sha:1419-1441) |
| R5/R6 | عمر المرجع ينتهي بنهاية النطاق؛ إرجاع مرجع لمحلي = E0515/E0106 | فحص «المرجع يهرب» عند الإرجاع وعلى إغلاق النطاق؛ تتبّع المرجع داخل البنى |
| R7 | حساسية المسار للنقل عبر if/else (NLL move checking) | النقل في فرع لا يُسمم الفرع الشقيق؛ إعادة تفعيل المتغير عند مفترق الدمج |

---

## 4. Q4 — ما هو خارج النطاق؟ (DEFER ≠ نسيان = قرار معماري)

1. **Region inference الكامل** — DEFER (المنطقة الحالية `Location` ترتيبية كافية لأهداف R4).
2. **Two-phase borrows** — DEFER. 3. **Polonius** — REJECT. 4. **NLL كامل** — DEFER.
5. **Send/Sync + اشتقاق auto-traits** — DEFER (`concurrency_return_send` سببه R1 لا Send).
6. **تحقق عبر-إجرائي كامل لأعمار المرجع** — DEFER.

أي اقتراح يخالف قناة `Place → AccessKind → Location → active_borrows → liveness` يُرفض في R4.

---

## 5. Q5 — الواجهات (APIs) التي لا يجوز كسرها

1. `OwnershipPass` (src/ownership_pass.rs): `new`, `set_type_props`, `set_node_type_ids`,
   `set_spans`, `run`, `diagnostics`, `valid`.
2. `OwnershipContext` (src/ownership_context.rs): `declare_variable`, `move_variable`,
   `check_use_variable`, `borrow_shared`, `borrow_mutable`, `can_mutate_variable`,
   `check_access`, `kill_borrows_on_access`, `bind_last_borrow_to_holder`,
   `update_last_use`, `is_moved`, `reinitialize`, `error`, `diagnostics`,
   `enter_scope`, `exit_scope`.
3. **المستهلك الإنتاجي الوحيد:** `src/main.rs:674-697` (CLI) — `set_type_props`,
   `set_node_type_ids`, `run`, `diagnostics()`.
4. `OwnershipSystem` المضمّن في `src/semantic/mod.rs:855,1097` — **لا يُمس** في R4.
5. `src/ownership_guard.rs` — `#[cfg(test)]` فقط (src/lib.rs:136-137) — حرّ التعديل.
6. **قناة الأحداث:** أي إصلاح يمر عبر `Place → AccessKind → Location → active_borrows →
   liveness`؛ لا مسارات جانبية.

---

## 6. Q6 — الاختبارات التي تصبح gates

**قائمة القياس الحالية (لا تنخفض):** `cargo test --lib` (1225/0، 7 ignored) ·
`ownership_r3b` (18) · `ownership_r3b6` (21) · `ownership_tests` (8) ·
`ownership_borrow` (5) · `ownership_move` (3) · `cargo check --lib` نظيف.

**قائمة قياس جديدة (مستهدفة لكل فجوة — تُكتب قبل الإصلاح وتفشل قبله):**
| الفجوة | اختبارات gate مقترحة |
|--------|---------------------|
| R1 | `return_copy_identifier`, `return_generic_param_identifier` (VALID) |
| R2 | `mut_borrow_short_conflict`, `mut_borrow_short_then_mutate` (INVALID) |
| R3 | `struct_of_copy_fields_copy`, `nested_struct_of_copy_copy` (VALID) |
| R4-B | `enum_match_constructor_pattern_valid`, `enum_match_tuple_pattern_valid` (VALID) |
| R5 | `return_local_ref_invalid`, `return_ref_param_valid` (INVALID/VALID) |
| R6 | `struct_ref_escape_scope`, `ref_holder_scope_exit` (INVALID) |
| R7 | `if_else_conditional_move_valid`, `nested_branch_move_valid` (VALID) |

**حالة 2026-08-14:** R4-B وR7 gates مكتوبة في `tests/ownership_r4_gates.rs` وخضراء (15/15)،
مع gate سالب إضافي `if_else_conditional_move_use_after_invalid` (INVALID) يثبّت السلوك
المحافظ (متحرك في كل الفرعين = متحرك بعد `إذا`). R1/R2/R3/R5/R6 gates سبق أن خضراء.

**حالة 2026-08-15:** R5/R6 gates خضراء وفحوصاتها في الشجرة (قائمة §0.2.3). R7.1 أُغلق
**كعدم وجود خلل** (لا استهلاك للـ match — العقد §4.2 + الـ semantic + الـ MIR كلها قراءة).
بند **R8** (اشتقاق Copy للتعدادات، §3.9) **مُنفَّذ وخضراوٍ** في هذه الجولة —
`tests/ownership_r8_gates.rs` 4/4: `enum_all_copy_is_copy` (VALID)،
`enum_move_payload_is_move` (INVALID)، `enum_mixed_is_move` (INVALID)،
`enum_copy_affects_ownership_checking` (VALID). تفاصيل التنفيذ في §2 R8.

---

## 7. Q7 — التبعيات مع LSP/DX / Team 1

- **لا يوجد دمج ownership في LSP حالياً** (`src/lsp/` صفر استدعاءات لـ `OwnershipPass`).
  «runtime gate DX-1 🟡» في `docs/compiler/shahin-dx-audit.md:480` هو تسمية تخطيطية
  (LSP Core Adapter Layer) وليس بوابة تشغيل.
- **المستهلك الوحيد اليوم:** CLI `src/main.rs:674-697`؛ صيغة `diagnostics()` عقد الدمج المستقبلي
  مع LSP — تُحفظ الاستقرارية.
- **لا تبعيات عكسية لـ R4** — R1–R7 كلها داخل الـ pass/المحرك/الواجهة الأمامية.
- **ملاحظة DX:** اعتماد R4 يرفع أخطاء false-positive (R1/R3/R4-B/R7) وfalse-negative (R2/R5/R6).

---

## 8. القرارات

### D-1 — دلالة `نص` (سلسلة): **مُحسمة بالعقد المجمّد** ✅

**القرار: `نص` نوع نقل (Move) — لا تغيير.**

**الأدلة:**
1. `spec/04_ownership.md` §3.3: «String (نص) — Heap data + Stack struct — **Move semantics** —
   &str / &mut str — Heap freed — Non-'static». و§4.1: النقل هو الافتراضي **إلا** إذا نفّذ النوع
   صفة النسخ. وspec/04_ownership_freeze.md: عقد رسمي مجمّد (2026-08-07) — أي تغيير يتطلب
   مقترحاً رسمياً + دليل ترحيل + موافقة المطوّرين + تحديث إصدار العقد. وفي §9.2 من العقد:
   تغيير سلوك النقل/الاستعارة = **C3/C4** (ADR + RFC + إعادة اعتماد كاملة).
2. `src/semantic_arena.rs:881-889`: `ArenaTypeKind::Str` مسجَّل صراحةً move-only مع تعليق يقتتبس
   §3.3. و`src/type_properties.rs:100-105`: `نص` غير موجود في `copy_names`؛ يقع على default
   `move_type()`.
3. **اختبارات ناجحة تصرّح بالدلالة Move:** `edge_use_after_move_basic`
   (`متغير س="نص"; ص=س; اطبع_نص(س) // ERROR: use after move`، تتوقع `!valid()`)،
   `edge_use_after_move_in_function_call`، `edge_use_after_move_in_loop`،
   و`stress_mixed_copy_move_types` (تعليق صريح: `متغير س2 = "نص"; // Move type`).
   تحويل `نص` إلى Copy **يكسر 3+ اختبارات ناجحة**.
4. **النسخ صريح فقط:** stdlib توفر `نص_نسخ(ن: نص) -> نص` (نصوص.sha:47، ast_to_mir.rs:1665
   → `shahin_str_copy`) — لا نسخ ضمني (مثل `String::clone` في rustc).
5. **اختبار ضابط:** `stress_complex_if_else_ownership` بنوع `عدد` Copy على صياغة صحيحة (`وإلا`)
   → `valid=true` ⇒ الفشل في نسخة `نص` ليس متعلقاً بمعنى النسخ إطلاقاً (الجذر الحقيقي: R7 فقط).

**متى يتغير هذا؟** فقط عبر C3/C4 (ADR + RFC + إصدار عقد جديد + إعادة اعتماد) — **خارج R4**.

### D-2 — موقع إصلاح R2 (`&م`) — **قيد القرار (التصميم مؤكد بالبروبات)**

| الخيار | الوصف |
|--------|-------|
| (أ) **Lexer** (مقترح ✅) | في `lexer.rs:753-838`: بعد `&`، `م` المتبوع بمسافة ثم حرف بداية معرّف = صيغة قصيرة ⇒ `MutRef` (انظر §2 R2 للقاعدة الكاملة). إصلاح واجهة أمامية لا يمس الملفين المحميين، ويجعل `&م س` تنتج `Ref(mutable=true) → Ident(س)` مطابقاً تماماً لـ `&متحرك س` — يغذي قناة الـ borrow الحالية بلا مسار جانبي. |
| (ب) Parser | إبقاء `&` كـ Ampersand وإعادة بناء MutRef في الـ parser — يترك خلل الـ `ExprStmt(س)` الضالة في الشجرة ويوسّع عمل الـ workaround المبعثر (`parser.rs:1014,2508,2613`) بدل إزالته. |
| (ج) تأجيل | توثيق الاختبارات الستة كـ pre-existing وخطأ سلبي — لا يُفضَّل (تقبل برنامجاً غير آمن). |

**تفاصيل التنفيذ (بعد الاعتماد):**
- تعديل واحد في `lexer.rs` فرع `&`؛ لا تغيير في `token.rs` ولا `parser.rs` ولا الملفين المحميين.
- استحالة الالتباس مع `&مصفوفة`/`&م.حقل`/`&م;` مؤكدة بالبروب (جدول §2 R2) — لا انحدار لأي اختبار ناجح.
- بعد الإصلاح، تكون workarounds الـ parser (`is_ampersand_meem` في `parser.rs:1014,2508,2613`)
  ميتة تلقائياً (محمية بـ `!is_mut_ref` ولن تُنفَّذ) — إزالتها **مؤجَّلة** (تنظيف اختياري، لا ضرورة لصحة R4).
- اختبارات gate المقترحة (§6): `mut_borrow_short_conflict`, `mut_borrow_short_then_mutate` (INVALID)
  + تأكيد node-level `ReferenceExpression.mutable == true` للهدف الصحيح (يصل إلى `borrow_mutable`).

### D-3 — ترتيب التنفيذ (بعد الاعتماد) — **قيد القرار**

الاقتراح: **R4.1 = R1** (return) ← **R4.2 = R5/R6** (dangling — سلامة) ← **R4.3 = R2** (lexer `&م`)
← **R4.4 = R3** (Copy للبنى) ← **R4.5 = R4-B** (أنماط منشئات التعداد — Parser فقط) ←
**R4.6 = R7** (النقل الشرطي path-sensitive — `ownership_pass`/`ownership_context` بآلية
restore/merge intersection). يُقسَّم حسب المخاطرة: false negative (سلامة) أولاً. كل خطوة تضيف
gates §6.

**حالة 2026-08-14:** خطوتا R4.5 (R4-B) وR4.6 (R7) **منفّذتان** — انظر «حالة التنفيذ» في §0
والقياس الكامل هناك. بقي R4.1–R4.4 خارج نطاق هذه الجولة (gates خضراء أصلاً).

### D-4 — موقع إصلاح R4-B — **منفَّذ (Parser) ✅**

| الخيار | الوصف |
|--------|-------|
| (أ) **Parser** (معتمد ✅) | تمديد `parse_match_pattern` (parser.rs:3171) لتفريع `Ident :: Ident` → `Pattern::EnumUnit`، و`Ident :: Ident ( bindings )` → `Pattern::EnumTuple` (ودعم فاصل `.` توافقاً مع `Pattern::string()`/convert.rs). إصلاح واجهة أمامية لا يمس الملفين المحميين؛ الدلالات (semantic/mod.rs:6472-6532) والتحويل (convert.rs:761-769) جاهزان بالفعل. |
| (ب) تأجيل | توثيق أذرع التعداد كـ parse error مسبق — مرفوض (مخالفة SPEC-023 المصادقة، والنحو موجود في الـ self-host). |

**حالة 2026-08-14: منفَّذ.** `parse_match_pattern` الآن يفرّع بعد `Ident`: `::`/`.` ثم `Ident` ⇒
`Pattern::EnumUnit`، وإن تلاها `(` ⇒ `Pattern::EnumTuple` (الروابط معرّفات/`_` بفاصلة، مسطّحة إلى
`Vec<String>` كما في AST). `=>` يعمل دون تغيير (يُبقى `cur_token` على آخر مفردة). أُكِّد بـ
`enum_match_constructor_pattern_valid`/`enum_match_tuple_pattern_valid` (GREEN).

**تفاصيل التنفيذ:** بعد `Ident`، إذا كان `peek` هو `::` أو `.` → نمط تعداد؛ نستهلك `::`/`.` ثم
نتوقع `Ident` (اسم المتغير). إن تلاها `(` نحلل الروابط (معرّفات/`_`) حتى `)` (بفاصلة بينها)،
مع إبقاء `cur_token` على آخر مفردة من النمط (كما يفعل الكود الحالي) كي يعمل منطق `=>` في
`parse_match_expression` دون تغيير. البنود الفرعية العميقة (أنماط داخل أنماط) **مؤجَّلة** —
نفس حدود الـ self-host (سطر TODO فيه).

---

## 9. المرجعيات

- `spec/04_ownership.md` §3.3 (نص Move)، §3.8 (Copy للبنى)، §4.1 (النقل الافتراضي)، §9.2 (C3/C4).
- `spec/04_ownership_freeze.md` — العقد المجمّد 1.0.
- `docs/compiler/r3-b-final-report.md`, `r3-b-6-rustc-invariant-differential.md`,
  `r3-b-access-borrow-state-machine.md`.
- `docs/compiler/r4-invariant-branch-merge.md` — مراجعة الـ Invariant لدمج الفروع
  (MoveState/ BorrowState): المعنى الدقيق، الـ lattice، تطابق التنفيذ، القيود المعروفة.
- `src/ownership_pass.rs` (R1:868-878 · R4-B:parse_match_pattern رابط · R7: فروع `إذا` في الزيارة · ref_holders:657-667,700-713).
- `src/lexer.rs:753-838`, `src/token.rs:104-105` (R2).
- `src/type_properties.rs:99-110`, `src/semantic_arena.rs:870-920` (R3, نص).
- `src/ownership.rs:1022-1030,1059,2184,2243` (أدوات dangling R5/R6).
- `src/main.rs:674-697` (واجهة CLI). · `src/semantic/mod.rs:855,1097` (مسار قديم محمي).
- **بروتوكول القياس:** تشخيصات probe حقيقية (2026-08-13) لكل من R1–R7، وقراءة UTF-8 مباشرة
  للملفات، لا عبر وحدة التحكم.
