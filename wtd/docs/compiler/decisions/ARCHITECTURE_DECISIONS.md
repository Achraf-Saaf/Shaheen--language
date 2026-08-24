# Architecture Decision Records (ADRs) — سجل القرارات المعمارية

> هذا الملف هو المرجع الرسمي لجميع القرارات المعمارية في مشروع مترجم شاهين.
> كل ADR يوثق **قرارًا**، **سياقه**، **بدائله**، **الخيار المختار**، و **نتائجه**.
>
> الهدف: بعد سنة، لا أحد يسأل "لماذا فعلنا هذا؟" — الجواب موجود هنا.

---

## ADR-001: Arena Pipeline Migration

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

المترجم الأصلي يستخدم `Box<dyn Statement>` + `Vec<Box<dyn Expression>>` لتمثيل AST. هذا الأسلوب يؤدي إلى:

1. تخصيصات متفرقة للذاكرة (fragmented allocations)
2. صعوبة تتبع العقد (لا يوجد `NodeId` موحد)
3. استحالة الإسناد المستقر (stable references) عبر مراحل التحويل
4. تعقيد الـ Visitor patterns (يحتاج `Box<dyn Visitor>` في كل مكان)

### القرار (Decision)

اعتماد **Arena-backed AST** (`ast_arena.rs`) مع:
- `Arena<Node>`: مصفوفة خطية (flat Vec) تحتوي جميع العقد
- `NodeId`: معرف فريد لكل عقدة (newtype `usize`)
- `InternPool`: لتوحيد النصوص (string interning)
- `SpanTable`: لتخزين مواقع المصدر

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|---------|-----------|
| `Box<dyn Node>` الحالي | تجزئة الذاكرة + صعوبة الاجتياز + لا NodeId |
| Typed arena (generational arena) | تعقيد إضافي بدون فائدة حالية |
| Visitor pattern على الـ Box AST | يأجل المشكلة ولا يحلها |
| إعادة كتابة كاملة (Greenfield) | تكلفة عالية، يفضل الترحيل التدريجي |

### النتائج (Consequences)

- **إيجابي**: ترحيل تدريجي على 4 مراحل (C1–C4)، مع استمرار عمل المسار القديم
- **إيجابي**: تمرير Pass Manager يرى `NodeId` كمرجع مستقر
- **إيجابي**: تمهيد للترجمة التزايدية (Incremental Compilation)
- **سلبي**: صيانة مسارين (old + arena) حتى C5
- **سلبي**: الحاجة لجسور توافق (compatibility layers) بين المسارين

### تفاصيل التنفيذ

- **C1**: تعريف `Arena<Node>` و `NodeId` و `InternPool` ✅
- **C2**: `SemanticArena` — التحليل الدلالي على الـ Arena ✅
- **C3**: `ArenaToMir` — توليد MIR من الـ Arena ✅
- **C4**: إزالة `legacy_type_adapter` — ستُحذف مع ast_to_mir
- **C5**: إزالة المسار القديم بالكامل — مخطط

**المراجع**: `src/ast_arena.rs`, `src/semantic_arena.rs`, `src/arena_to_mir.rs`, `docs/architecture/ast.md`

---

## ADR-002: Single Source of Truth for Types

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

قبل هذا القرار، كان هناك **3 أنظمة Types** مستقلة في المترجم:

1. **ShahinType** (`semantic.rs`) — النوع الدلالي القديم (24 variant enum)
2. **TypeKind** (`semantic_arena.rs`) — النوع في الـ SemanticArena
3. **TypeContext** (`type_context.rs`) — ربط الأنواع بـ MIR TypeId

وظيفة `legacy_type_adapter` في `ast_to_mir.rs` هي **جسر مؤقت** للمسار القديم فقط — تحل الأنواع من النص (string re-parsing) للتوافق مع AST القديم.

### القرار (Decision)

**SemanticArena** هو المصدر الوحيد للحقيقة النوعية (Single Source of Truth).

- جميع الأنواع تُحل عبر `SemanticArena::type_of(node_id)`
- الـ Arena pipeline لا يستخدم `legacy_type_adapter` أبدًا
- الدالة معزولة في `ast_to_mir.rs` وستُحذف معه

### البدائل المرفوضة

| البديل | سبب الرفض |
|---------|-----------|
| نقل `legacy_type_adapter` إلى `semantic.rs` | يخفي الدين التقني — الأفضل إبقاؤه ظاهرًا في `ast_to_mir` |
| ربطها بـ `SemanticArena` الآن | لا فائدة — المسار القديم لا يملك NodeId |
| إزالة فورًا | لا يمكن — المسار القديم يعتمد عليه |

### النتائج

- **إيجابي**: جميع الميزات الجديدة تبدأ بنظام أنواع موحد (Arena)
- **إيجابي**: الدين التقني مرئي ومسمى — `legacy_type_adapter` في ast_to_mir فقط
- **سلبي**: لا يزال موجودًا للمسار القديم — سيُحذف مع إزالة ast_to_mir

### سياسة Shahin Compiler Policy v1.1 — Rule 2

> جميع الأنواع الجديدة يجب أن تأتي من `SemanticArena`، ولا يُعاد حل أي نوع من النص في المسار الجديد.
> `legacy_type_adapter` مسموح فقط في `ast_to_mir.rs` للمسار القديم.

**المراجع**: `src/semantic_arena.rs`, `src/ast_to_mir.rs`, `src/type_context.rs`

---

## ADR-003: Ownership Signature as Single Source of Truth

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

قبل هذا القرار، كان نظام الملكية (Ownership) في شاهين يعتمد على مسارات احتياطية متعددة (fallback paths). عندما يفشل مسار، يحاول مسار آخر، مما يؤدي إلى:
- سلوك غير متوقع (unpredictable)
- صعوبة تصحيح الأخطاء
- تناقض في قرارات الملكية

### القرار (Decision)

`FunctionOwnershipSignature` هو المصدر الوحيد لقرارات الملكية.

- جميع قرارات الملكية تُتخذ عبر التوقيع (Signature) فقط
- **صفر** مسارات احتياطية (Zero fallback paths)
- الـ Signature Validator يتحقق بعد كل Pass أن القرارات متسقة

### النتائج

- **إيجابي**: سلوك الملكية أصبح متوقعًا وقابلًا للاختبار
- **إيجابي**: 14 توقيعًا موثّقًا في الاختبارات
- **إيجابي**: إمكانية التحقق الآلي من صحة القرارات
- **سلبي**: بعض الأنماط المعقدة (closures, higher-ranked) تحتاج توسيع التوقيعات

**المراجع**: `src/ownership.rs`, `src/borrow_check.rs`, `src/nll.rs`, `src/polonius.rs`

---

## ADR-004: SourceManager with BytePos/SourceSpan

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

سابقًا، المواقع في المصدر كانت تُحسب يدويًا (line:column) في كل مرحلة. هذا أدى إلى:
- بطء (حساب line:column في كل خطأ)
- عدم دقة (كل مرحلة تحسب بشكل مختلف)
- تعقيد الكود (كل دالة خطأ تحتاج إعادة حساب)

### القرار (Decision)

اعتماد **SourceManager** مع:
- `FileId`: معرف opaque للملف
- `BytePos`: موقع بايت مطلق داخل الملف
- `SourceSpan`: `{file, start, end}` — 12 بايت، Copy

القاعدة الأساسية: **الأخطاء لا تحسب line:column أبدًا** — تطلب `SourceManager.display(span)` فقط.

- Lexer ينتج `Token { kind, span }`
- Parser يمرر spans من التوكنز إلى AST
- جميع التشخيصات تستخدم `SourceManager.display(span)`

### النتائج

- **إيجابي**: أداء أفضل (حساب spans سريع، line:column كسول)
- **إيجابي**: دقة موحدة عبر جميع المراحل
- **سلبي**: Span migration (Phase 3) لم تكتمل — بعض العقد لا تحمل Span بعد

**المراجع**: `src/source_manager.rs`, `docs/compiler_architecture.md`

---

## ADR-005: Pass Manager Architecture

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 |

### السياق (Context)

أولاً، تحويلات MIR كانت تُنفذ كدوال مستقلة في ترتيب ثابت. هذا جعل:
- إضافة Pass جديد يحتاج تغيير الترتيب العالمي
- التحليلات (analysis) لا تعيد استخدام نتائج بعضها
- الاعتماديات غير واضحة

### القرار (Decision)

اعتماد **Pass Manager** مع:
- `Pass` trait: `fn run(&self, mir: &mut MirFunction, analysis: &mut AnalysisManager)`
- `AnalysisManager`: يخبئ نتائج التحليلات ويعيد استخدامها
- تكامل مع MIR Pipeline:
  ```
  canonicalize → mir-validate → constant-fold → dce →
  copy-propagation → gvn → licm → mir-validate →
  cfg → liveness → alias-analysis → memory-ssa →
  escape-analysis → mir-to-ir
  ```
- `AnalysisManager` auto-satisfies: إذا Pass A يحتاج Analysis B، يُحسب B تلقائيًا

### النتائج

- **إيجابي**: إضافة Pass جديد = implement trait + register
- **إيجابي**: التحليلات تعيد استخدام نتائج بعضها تلقائيًا
- **إيجابي**: `execution_order.md` يوثق ترتيب التنفيذ والاعتماديات
- **سلبي**: بعض Passes لا تزال خارج الـ Pass Manager

**المراجع**: `src/pass_manager/`, `src/mir_optimize.rs`, `execution_order.md`

---

## ADR-006: Text-based LLVM IR Generation

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P2 |

### السياق (Context)

شاهين يحتاج إلى توليد كود آلي (code generation). الخيارات كانت:
1. استخدام inkwell (Rust bindings لـ LLVM C API) — لكن LLVM 17 غير متوفر، عندنا LLVM 18.1.0
2. استخدام qamar (bindings مخصصة لـ LLVM 18)
3. توليد نص LLVM IR مباشرة

### القرار (Decision)

توليد LLVM IR كنص (text string) عبر `mir_to_ir.rs`، ثم معالجته عبر **qamar** (ربط مخصص لـ LLVM 18.1.0):

```
mir_to_ir → text IR → qamar → llc.exe → gcc.exe → .exe
```

- `mir_to_ir.rs` ينتج `define` functions مع `alloca`/`store`/`load` patterns
- qamar ينادي `llc.exe` و `gcc.exe` لإنتاج التنفيذي النهائي

### البدائل المرفوضة

| البديل | سبب الرفض |
|---------|-----------|
| inkwell مع LLVM 17 | LLVM 18.1.0 مثبت، تعارض في الإصدار |
| qamar API المباشر | qamar لا يزال قيد التطوير |
| C codegen | تعقيد إضافي، يحتوي على أخطاء target-specific |

### النتائج

- **إيجابي**: تحكم كامل بنص LLVM IR المولد
- **إيجابي**: سهولة تصحيح الأخطاء (قراءة النص مباشرة)
- **إيجابي**: 14 اختبار Golden LLVM تؤكد صحة التوليد
- **سلبي**: أداء أقل من استخدام LLVM IR Builder API
- **سلبي**: صيانة أطول (توليد نص يحوي أخطاء إملائية محتملة)

**المراجع**: `src/mir_to_ir.rs`, `src/qamar/`

---

## ADR-007: Arabic-first Token & Keyword Design

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-03 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

شاهين هي **لغة برمجة عربية** — جميع الكلمات المفتاحية (keywords) يجب أن تكون بالعربية.

### القرار (Decision)

- جميع الكلمات المفتاحية بالعربية: `متغير`, `دالة`, `اذا`, `بينما`, `ارجع`, `هيكل`, `نوع`, `استورد`
- المشغلات (operators) تبقى دولية: `+`, `-`, `*`, `/`, `=`, `==`, `!=`, `<`, `>`
- دعم كامل لليونيكود: تشكيل، كشيدة، تطبيع الحروف (أ/إ/آ → ا، ة → ه، ى → ي)
- الـ Lexer (14 حالة DFA) يعالج العربية مباشرة

### النتائج

- **إيجابي**: لغة برمجة عربية حقيقية، ليست مجرد ترجمة حرفية
- **إيجابي**: المجتمع العربي يمكنه البرمجة بلغته الأم
- **سلبي**: صعوبة في أدوات التحرير (بعض المحررات لا تدعم RTL)
- **سلبي**: صعوبة في أدوات الطرف الثالث (linters, formatters)

**المراجع**: `src/lexer.rs`, `src/token.rs`, `LANGUAGE_GRAMMAR.md`, `LEXER_FSM.md`

---

## ADR-008: Dual Pipeline Coexistence Strategy

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

مع بدء ترحيل الـ Arena، أصبح للمترجم مساران (pipelines):

| المسار | AST | MIR Lowering | الحالة |
|---------|-----|-------------|--------|
| القديم (Old) | `Box<dyn Node>` | `AstToMir` | صيانة فقط |
| الجديد (Arena) | `Arena<Node>` | `ArenaToMir` | نشط |

السؤال: كيف ندير مسارين معًا دون فوضى؟

### القرار (Decision)

اعتماد استراتيجية **التعايش المتحكم به** (Controlled Coexistence):

1. **Old pipeline = Maintenance Only**: لا ميزات جديدة، إصلاحات حرجة فقط
2. **Arena pipeline = Default**: جميع الميزات الجديدة تذهب هنا
3. **Cross-Pipeline Verification**: البرامج في مجموعة الميزات المشتركة يجب أن تنتج MIR/LLVM مكافئًا بين المسارين
4. **Compatibility Layers**: جسور مؤقتة (مثل `resolve_type_from_identifier`) مسموح بها لكن موثقة في `TECHNICAL_DEBT.md`
5. **C5**: نهاية التعايش — إزالة المسار القديم بالكامل

### القواعد (Shahin Compiler Policy v1.1)

- **Rule 1**: لا ميزات جديدة في `ast_to_mir.rs` إلا إصلاحات حرجة
- **Rule 8**: جميع الجسور المؤقتة موثقة في `TECHNICAL_DEBT.md`

### النتائج

- **إيجابي**: تطوير الميزات الجديدة لا يتوقف على إكمال الترحيل
- **إيجابي**: اكتشاف الأخطاء مبكرًا عبر المقارنة بين المسارين
- **سلبي**: صيانة مزدوجة (تكلفة)
- **سلبي**: بعض الميزات متاحة في مسار دون الآخر (يحتاج توثيق في `KNOWN_LIMITATIONS.md`)

**المراجع**: `src/regression_harness.rs`, `src/ast_to_mir.rs`, `src/arena_to_mir.rs`

---

## ADR-009: Grammar Freeze at Grammar 1.0

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-03 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

قواعد اللغة (grammar) كانت تتغير مع كل إضافة. هذا جعل:
- كتابة الاختبارات صعبة (tests تحتاج تحديثًا مستمرًا)
- التوثيق دائمًا خلف التغيرات
- أدوات الطرف الثالث (LSP, formatter) غير مستقرة

### القرار (Decision)

**تجميد قواعد اللغة** (Grammar Freeze) بدءًا من 2026-07-03.

- لا تغييرات على الـ grammar إلا بعد موافقة الـ Architect
- جميع الإضافات الجديدة يجب أن تكون متوافقة مع Grammar 1.0
- Grammar 1.0 موثقة في `LANGUAGE_GRAMMAR.md` و `PRATT_PARSER.md`

### النتائج

- **إيجابي**: استقرار في الاختبارات والتوثيق
- **إيجابي**: LSP يمكنه الاعتماد على grammar ثابت
- **إيجابي**: المجتمع يمكنه البدء بتعلم اللغة دون خوف من التغيرات
- **سلبي**: بعض الميزات المستقبلية قد تحتاج Grammar 2.0

**المراجع**: `LANGUAGE_GRAMMAR.md`, `PRATT_PARSER.md`, `TOKEN_SPEC.md`

### الملحق: تعديلات (Amendments)

| التاريخ | التعديل | السند |
|---------|---------|-------|
| 2026-07-31 | **ADR-009 Amendment 01 (I9.3)** — توسعة `impl_trait` لدعم معاملات نوعية صريحة داخل `<>` وهدف impl عام. الـ Grammar هو المرجع دائمًا والـ parser يتبعه. التفاصيل: `docs/compiler/i9-3-generic-impl-rfc.md` + تحديث `LANGUAGE_GRAMMAR.md` §6/§10 في هذا التاريخ | RFC I9.3 (Approved) |

> **قاعدة التعديل**: أي تعديل على Grammar 1.0 يُسجَّل هنا كـ Amendment مرقّم مع تاريخه ووثيقته السندة. Grammar 1.0 تبقى مجمّدة ما عدا التعديلات المسجلة رسميًا.

---

## ADR-010: Qamar — Custom LLVM 18 Binding

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P2 |

### السياق (Context)

LLVM 18.1.0 مثبت على النظام، لكن inkwell يدعم LLVM 17 فقط. الحاجة إلى:
1. ربط LLVM API (توليد كود آلي، تحسينات)
2. تشغيل `llc.exe` و `gcc.exe` كأدوات خارجية

### القرار (Decision)

إنشاء **qamar** — ربط مخصص لـ LLVM 18.1.0:
- تغليف FFI calls لـ LLVM C API
- تشغيل `llc.exe` و `gcc.exe` لإنتاج الـ executable
- معالجة نص LLVM IR المولد من `mir_to_ir.rs`

### النتائج

- **إيجابي**: الاستفادة من LLVM 18 مع ميزاته الجديدة
- **إيجابي**: qamar مخصص لتلبية احتياجات شاهين بالضبط
- **سلبي**: qamar لا يزال يفتقر إلى بعض ميزات LLVM API (debug info, оптимизации متقدمة)
- **سلبي**: صيانة إضافية (مقارنة بـ inkwell الجاهز)

**المراجع**: `src/qamar/`

---

## ADR-011: Polonius-style Borrow Checker

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-06 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

نظام الاقتراض (Borrow Checking) في شاهين يحتاج إلى:
1. التعامل مع العربية (أسماء متغيرات عربية)
2. دورة حياة (lifetimes) دقيقة
3. توافق مع نظام الملكية (Ownership signatures)

### القرار (Decision)

اعتماد مدقق اقتراض بأسلوب **Polonius** + **NLL** (Non-Lexical Lifetimes):
- 10 خطوات في pipeline الاقتراض
- Region inference عبر SCC-based constraint solving
- Closure capture analysis (Borrow/MutBorrow/Move)
- Move tracking (MoveOut/Init tracking with locations)
- Drop elaboration (إسقاط شرطي بناءً على حالة التهيئة)

### النتائج

- **إيجابي**: دقة عالية في تتبع الاقتراض
- **إيجابي**: رسائل خطأ مفصلة بالعربية
- **إيجابي**: 14 اختبار توقيع ملكية موثقة
- **سلبي**: أداء — حل constraints عبر SCC قد يكون مكلفًا
- **سلبي**: بعض الحالات الحدية (higher-ranked, patterns) غير مغطاة

**المراجع**: `src/borrow_check.rs`, `src/nll.rs`, `src/polonius.rs`, `src/region_inference.rs`

---

## ADR-012: Golden Test Framework for LLVM IR

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 |

### السياق (Context)

التأكد من أن توليد LLVM IR صحيح يتطلب:
1. اختبارات لا تتحطم عند كل تغيير بسيط
2. طريقة سهلة لتحديث النتائج المتوقعة
3. تغطية شاملة للحالات (عدد، منطقي، نص، هيكل، arrays, &م)

### القرار (Decision)

إطار اختبار **Golden LLVM**:
- كل اختبار = مجلد في `tests/golden/llvm/` يحتوي `source.sha`
- `expected.ll`: النص LLVM IR المتوقع
- `REGENERATE_GOLDEN=1`: إعادة توليد `expected.ll` تلقائيًا
- التكامل مع `cargo test`

### النتائج

- **إيجابي**: 14 اختبار LLVM ذهبي (golden)
- **إيجابي**: سهولة التحديث (متغير بيئة واحد)
- **إيجابي**: اكتشاف الانحدارات (regressions) فورًا
- **سلبي**: golden tests لا تتحقق من صحة السلوك (behavior)، فقط من النص المولد

**المراجع**: `tests/golden_test.rs`, `tests/golden/`

---

## ADR-013: Canonical Type Identity

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |

### السياق (Context)

قبل هذا القرار، كانت هناك **3 أنظمة هوية نوعية** تنتج TypeId في المترجم:

1. **SemanticArena** — `intern_type(ArenaTypeKind) → sem_arena::TypeId` ✅ المصدر الرسمي
2. **TypeContext** — `intern_type(ShahinType) → mir::TypeId` ❌ منافس غير قانوني
3. **Test/construction code** — `TypeId(0)`, `TypeId(1)`, ... ❌ إنشاء مباشر

المشكلة ليست مجرد "وجود 3 تعريفات"، بل **إعادة إنشاء الهوية**:

```
SemanticArena.TypeId(42)          ← هوية أصيلة
        │
        ▼  map_semantic_type()
    ShahinType::Struct("Point")    ← تفقد الهوية
        │
        ▼  TypeContext.intern_type()
    mir::TypeId(7)                 ← هوية جديدة، غير مرتبطة
```

البيانات نفسها، لكن الهوية مختلفة. هذا يجعل تتبع النوع عبر مراحل المترجم مستحيلًا — لا يمكنك أبدًا أن تسأل "هل TypeId(42) في SemanticArena هو نفسه TypeId(7) في MIR؟"

### القرار (Decision)

أربعة أسئلة وأربعة أجواب:

#### سؤال 1: من ينتج TypeId؟

**SemanticArena فقط.** هي المالك الوحيد والمنتج الوحيد للهويات النوعية.

- `SemanticArena::intern_type(ArenaTypeKind) → TypeId` هو الطريق الوحيد
- لا يجوز لأي مرحلة أخرى (Parser, Analyzer, MIR, Optimizer, LLVM) إنتاج TypeId جديد
- `TypeId::new()` خاص بـ SemanticArena (Constructor غير public)

#### سؤال 2: هل يجوز إعادة إنشاء TypeId؟

**لا.** ممنوع تمامًا تحويل:
```
TypeId → ShahinType → intern() → TypeId جديد
```
هذا يسمى **Identity Recreation** وهو السبب الجذري للمشكلة. الهوية تضيع ثم تُخلق من جديد برقم مختلف.

#### سؤال 3: هل يجوز تحويل ShahinType → TypeId خارج SemanticArena؟

**لا.** ShahinType هو **تمثيل عرضي (View)** وليس مصدر هوية.

- أي تحويل ShahinType → TypeId يجب أن يمر عبر `type_bridge.rs` (يجري إنشاؤه في C2-A-S4)
- يستخدم هذا التحويل للقراءة فقط (View) — لا ينتج هوية جديدة
- بل يسترجع TypeId الموجود مسبقًا في SemanticArena

#### سؤال 4: هل TypeContext Registry؟

**لا.** TypeContext ليس Registry.

- لا يملك هويات مستقلة
- لا ينتج TypeIds جديدة
- TypeContext = **Type Query Service** فقط
- خدماته: `lookup_layout()`, `lookup_size()`, `lookup_alignment()`, `lookup_drop()`, `lookup_copy()`
- كلها تستدعي SemanticArena داخليًا

### الأسئلة الأربعة بعد القرار

| السؤال | قبل ADR-013 | بعد ADR-013 |
|---------|-------------|-------------|
| من ينتج TypeId؟ | SemanticArena + TypeContext + كود عشوائي | SemanticArena فقط |
| هل يجوز إعادة إنشاء TypeId؟ | نعم (ضمنيًا) | لا — INV-11 |
| هل يجوز ShahinType → TypeId خارج Arena؟ | نعم (في كل مكان) | لا — فقط عبر type_bridge.rs |
| هل TypeContext Registry؟ | نعم (ضمنيًا) | لا — Query Service فقط |

### البدائل المرفوضة

| البديل | سبب الرفض |
|---------|-----------|
| ترك الوضع الحالي (3 TypeIds) | يعمق المشكلة — كل ميزة جديدة ستضاعف الدين |
| توحيد TypeId فقط دون معالجة TypeContext | يحل الأعراض لا السبب — Identity Recreation سيبقى |
| نقل TypeContext داخل SemanticArena | يلوث SemanticArena بمنطق MIR — TypeContext دوره Query، ليس تخزين |
| إزالة SemanticArena والاحتفاظ بـ TypeContext | SemanticArena هي SSOT لكل المعرفة الدلالية، TypeContext هو مجرد استعلام لـ MIR |

### النتائج

- **إيجابي**: Identity Flow يصبح خطيًا — TypeId واحد ينتقل عبر كل مراحل المترجم
- **إيجابي**: إضافة Traits وGenerics تصبح أسهل — كلها تبني فوق هوية موحدة
- **إيجابي**: قواعد قابلة للفحص آليًا — لا `intern_type` خارج Arena، لا ShahinType → TypeId خارج bridge
- **سلبي**: يحتاج تغيير 19 موقع استدعاء في `arena_to_mir.rs`
- **سلبي**: المسار القديم (`ast_to_mir.rs`) بـ 84 استدعاء سيبقى مؤقتًا حتى C5

### تفاصيل التنفيذ

```
C2-A-S2.1:
  Phase 1: ADR-013 + INV-10 + INV-11 (هذا الملف)
  Phase 2: ArenaToMir → يقرأ TypeId من SemanticArena مباشرة
  Phase 3: TypeContext → Query Service (يزال intern_type منه)
  Phase 4: #[deprecated] intern_type → panic/unreachable! → حذف
```

### المراجع

- `docs/compiler/decisions/CAMPAIGN2_TYPE_INVENTORY.md`
- `docs/compiler/decisions/CAMPAIGN2_BOUNDARY_MAP.md`
- `docs/compiler/INVARIANT_REGISTRY.md` — INV-10, INV-11
- `src/semantic_arena.rs` — `intern_type()` (الطريق الوحيد المسموح به)
- `src/type_context.rs` — سيصبح Query Service
- `src/arena_to_mir.rs` — 19 استدعاء `intern_type()` يجب أن تتحول إلى استعلامات

---

## ADR-014: Canonical Type Translation Boundary

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 |

### السياق (Context)

بعد إغلاق Identity Recreation Sites في PR-2B.3، أصبح لـ `mir_type_id_of()` ثلاث وظائف في مكان واحد:

1. **Cache lookup** — تجنب إعادة ترجمة نفس النوع
2. **Translation** — تحويل `semantic::TypeId` → `mir::TypeId`
3. **Boundary enforcement** — جميع التحويلات تمر عبر نقطة واحدة

لكن لا يوجد حاليًا قرار رسمي بأن هذه النقطة هي **الحدود الوحيدة المسموحة** لتحويل الهوية النوعية.

بدون هذا القرار، قد تظهر مستقبلًا نقاط تحويل جديدة (مثلاً عند إضافة Traits أو Generics) مما يعيد مشكلة Identity Recreation من جديد.

### القرار (Decision)

1. **`mir_type_id_of()` هي Canonical Translation Boundary الوحيدة** — كل تحويل من `semantic::TypeId` إلى `mir::TypeId` يمر حصرًا عبرها
2. **`ref_type_of()` هي Composite Construction المسموح بها فقط** — إنشاء Ref/ Wrap حول `mir::TypeId` موجود، ولا تُعتبر Identity Recreation بل Lowering Artifact
3. **`init_primitive_types()` هي Bootstrap للمعرفة الأولية** — قد تختفي بعد توحيد Type System، لكنها حاليًا Identity Translation وليست Recreation
4. **ممنوع إنشاء نقاط تحويل جديدة** — أي كود مستقبلي يحتاج `semantic::TypeId → mir::TypeId` يجب أن يستخدم `mir_type_id_of()` أو `ref_type_of()` فقط

### البدائل المرفوضة

| البديل | سبب الرفض |
|--------|-----------|
| السماح بأي نقطة تحويل (كما كان قبل C2) | يعيد Identity Recreation — كل ميزة جديدة ستضيف تحويلاً جديدًا |
| حظر `intern_type()` كليًا الآن | مازالت هناك حاجة لـ ref_type_of() و init_primitive_types() |
| نقل كل شيء إلى SemanticArena | `Ref` composite ليس له وجود في SemanticArena — هو Lowering Artifact خاص بـ MIR |

### النتائج

- **إيجابي**: Identity Flow محدود بقناة واحدة — يسهل تدقيقه واختباره
- **إيجابي**: إضافة Traits/Generics ستمر حتمًا عبر `mir_type_id_of()` وليس عبر `map_semantic_type()` المباشر
- **إيجابي**: يمكن مستقبلًا استخراج `type_bridge.rs` كوحدة مستقلة
- **سلبي**: بقايا test-only (fallbacks في self-param) ما زالت تتجاوز الـ boundary عند استخدام SemanticArena فارغ

### المراجع

- `src/arena_to_mir.rs` — `mir_type_id_of()` (line 71), `ref_type_of()` (line 51)
- `docs/compiler/decisions/ARCHITECTURE_DECISIONS.md` — ADR-013
- `docs/compiler/INVARIANT_REGISTRY.md` — INV-10, INV-11
- `docs/compiler/decisions/CAMPAIGN2_BOUNDARY_MAP.md`

---

## ADR-015: Campaign 2-B Migration Trigger Rule

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 |

### السياق (Context)

بعد إغلاق Identity Recreation Sites في C2-A، أصبح السؤال الجديد: **ما الذي يُرحَّل إلى SemanticArena وماذا يُترك؟**

الخطر الحقيقي في C2-B هو **التوسع** — أن تتحول الحملة إلى "استبدال ShahinType بـ TypeId" في كل مكان دون تمييز، مما يؤدي إلى:
- كسر أعمال لا ينبغي كسرها (Views, Temporaries)
- إضافة تعقيد لـ SemanticArena دون حاجة (States, Artifacts)
- تأخير غير ضروري

هناك قاعدة أساسية يجب توثيقها كمبدأ معماري قبل أي ترحيل: **وجود ShahinType في حقل ليس سببًا كافيًا للترحيل. السبب الوحيد هو أن هذا الحقل يمثل حقيقة عن البرنامج ولا يمكن إعادة توليدها.**

### القرار (Decision)

1. **لا يُرحَّل أي حقل لمجرد أنه يحتوي `ShahinType`** — يُرحَّل فقط إذا كان يمثل:
   - **(A) Canonical Knowledge** — الحقل يملك حقيقة عن البرنامج لا يمكن إعادة توليدها من Arena
   - **(E) Legacy Storage** — الحقل يكرر معرفة موجودة في Arena، ويجب حذفه لا ترحيله
2. **يُترك كل حقل في الفئات التالية دون ترحيل:**
   - **(B) Derived View** — يُشتق بالكامل من Arena، لا يحتوي معرفة مستقلة
   - **(C) Execution State** — حالة تحليل مؤقتة، لا تمثل حقيقة عن البرنامج
   - **(D) Translation Artifact** — يظهر أثناء التحويل بين مرحلتين، ليس SSOT
3. **كل ترحيل يجب أن يجتاز اختبار "الاستغناء عن المصدر"** — إذا أمكن إعادة توليد الحقل من Arena في أي لحظة، فهو ليس Storage ويُترك

### البدائل المرفوضة

| البديل | سبب الرفض |
|--------|-----------|
| ترحيل كل `ShahinType` في المشروع | حملة بلا نهاية — تكسر Views و Temporaries دون داعٍ |
| ترحيل فقط `HashMap<ShahinType>` | يضيّع `Vec<ShahinType>` التي قد تكون Storage (مثل `TypeContext.types`) |
| الانتظار حتى C5 ثم الترحيل الكلي | الدين المعماري يزداد مع كل commit — C2-B هو الوقت الأمثل |
| تقسيم C2-B حسب الملف (semantic.rs أولاً) | الأفضل التقسيم حسب الفئة المعمارية، ليس حسب الموقع في الملفات |

### النتائج

- **إيجابي**: C2-B تبقى محدودة — فقط A و E يُلمسان
- **إيجابي**: B و C و D تبقى كما هي — لا تغيير في الـ Views ولا Temporaries ولا Artifacts
- **إيجابي**: معيار واضح لكل قرار ترحيل — يجيب على "لماذا هذا الحقل بالذات؟"
- **سلبي**: يحتاج تصنيفًا دقيقًا لكل حقل — تصنيف خاطئ = إما ترحيل غير ضروري أو إبقاء Storage خطير

### المراجع

- `docs/compiler/decisions/CAMPAIGN2_TYPE_INVENTORY.md` — الجرد الحالي
- `docs/compiler/INVARIANT_REGISTRY.md` — INV-10, INV-11
- `docs/compiler/decisions/ARCHITECTURE_DECISIONS.md` — ADR-014

---

## ADR-016: Registration Queue Ownership

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول |
| **المالك** | Architecture |
| **الأولوية** | P0 |

### السياق (Context)

بعد PR-3 أصبح هناك نوع جديد من المكونات المعمارية: **Registration Queue** (مثل `pending_structs`). هذا المكون هو قناة نقل مؤقتة بين Producer (SemanticAnalyzer) و Owner (SemanticArena). السؤال: من يملك دورة حياة هذه الـ Queue؟

### القرار (Decision)

Registration Queues are owned exclusively by SemanticAnalyzer.

لا يحق لأي نظام فرعي آخر:
- إنشاء Queue جديد
- تعديل Queue
- Flush الـ Queue
- القراءة من Queue كبديل عن Arena

فقط SemanticAnalyzer هو المسؤول عن دورة حياة الـ Queue بالكامل.

**التفاصيل**:
1. الـ Queue تُنشأ في `SemanticAnalyzer::new()` فارغة
2. الـ Queue تُمتلأ فقط أثناء مرحلة التسجيل (قبل `analyze_with_arena`)
3. الـ Queue تُفرغ (Flush) مرة واحدة فقط في `analyze_with_arena()` قبل التحليل
4. بعد Flush، Queue تبقى فارغة — `debug_assert!(queue.is_empty())` بعد Flush
5. إذا Arena موجودة، لا يجوز القراءة من الـ Queue — كل الاستعلامات تذهب إلى Arena

### البدائل المرفوضة

| البديل | سبب الرفض |
|--------|-----------|
| Queue عامة يقرأها أي مكون | يكسر مبدأ Single Source of Truth — قد يُقرأ الـ Queue كبديل عن Arena بعد Flush |
| Queue منفصلة لكل نوع معرفة | مقبول حالياً، لكن إذا زادت عن 4 Queues يُفضل تجميعها في `PendingSemanticRegistration` |
| Queue تبقى بعد Flush للقراءة منها | يُعيد تقديم Secondary Storage — يتعارض مع ADR-015 |

### النتائج

- **إيجابي**: الملكية واضحة — SemanticAnalyzer يملك الـ Queue، SemanticArena يملك المعرفة
- **إيجابي**: INV-12 و INV-13 يصبحان قابلين للتحقق — `debug_assert!` يضمن Flush
- **إيجابي**: أي Pending buffer جديد يتبع نفس النمط — لا حاجة لآلية جديدة لكل نوع
- **سلبي**: يحتاج معرفة أي الـ Queues موجودة — يجب توثيقها في C2-B2

### المراجع

- `spec/invariants.md` — INV-12, INV-13
- `docs/compiler/decisions/C2-B2_MIGRATION_PLAN.md` — Registration Queue model
- `src/semantic.rs` — `pending_structs`, `PendingFunctionRegistration`

---

## الملحق: قالب ADR

```markdown
## ADR-NNN: [العنوان]

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | YYYY-MM |
| **الحالة** | ✅ مقبول / ❌ مرفوض / 🔄 مقترح |
| **المالك** | [الفريق] |
| **الأولوية** | P0-P3 |

### السياق (Context)
[المشكلة التي أدت إلى هذا القرار]

### القرار (Decision)
[الخيار المختار مع شرح]

### البدائل المرفوضة (Rejected Alternatives)
[جدول البدائل مع أسباب الرفض]

### النتائج (Consequences)
[الآثار الإيجابية والسلبية]

### المراجع
[روابط للملفات ذات العلاقة]
```

---

## ADR-016: Canonical Type System — نظام الأنواع الكانوني

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 |
| **الحالة** | ✅ مكتمل (Completed) |

### السياق (Context)

قبل ADR-016، كان المترجم يمتلك ثلاثة تعريفات منفصلة للنوع (Type Identity):

1. `semantic_arena::TypeId` — المخزن الأصلي في SemanticArena
2. `mir::TypeId` — نسخة منفصلة في طبقة MIR
3. `intern::TypeId` — نسخة ثالثة في نظام الإدخار (Interner)

هذا التعدد أدى إلى:
- ازدواجية في الملكية (dual ownership)
- صعوبة تحديد مصدر الحقيقة
- احتمال عدم التزامن بين المخازن
- تعقيد إضافة ميزات جديدة (Generics, Borrow Checker)

### القرار (Decision)

اعتماد **نظام أنواع كانوني** (Canonical Type System) يعتمد على:

1. **مصدر واحد للهوية النوعية** (Single Type Identity)
   - `CompilerTypeId = semantic_arena::TypeId`
   - جميع الواجهات بين الوحدات تستخدم `CompilerTypeId`

2. **مصدر واحد للمعرفة الدلالية** (Single Semantic Knowledge)
   - `SemanticArena` يملك `TypePropertyMap`
   - لا توجد نسخ مكررة في أي مكون آخر

3. **تخصيص واحد للهوية** (Single Allocation)
   - `SemanticArena::intern_type()` هو المخصص الوحيد
   - لا يوجد `TypeInterner` في المسار الكانوني

### المبادئ الأساسية (Core Principles)

| المبدأ | الوصف |INV |
|--------|--------|-----|
| **مصدر واحد للهوية** | لا يوجد سوى `semantic_arena::TypeId` | INV-10 |
| **مصدر واحد للمعرفة** | `SemanticArena` يملك كل Metadata | INV-09 |
| **تخصيص واحد** | لا يوجد `intern_type()` في المسار الكانوني | A2.3.6 |
| **واجهة موحدة** | `CompilerTypeId` في كل مكان | A1.0 |

### التدفق الرسمي (Official Type Flow)

```
AST
  ↓
SemanticArena
  ↓  (ArenaTypeKind → TypeId)
CompilerTypeId
  ↓  (identity — no conversion)
ArenaToMir
  ↓
MIR Instructions
  ↓
LLVM IR
```

**ممنوعات (Forbidden Patterns):**
- `intern_type()` خارج SemanticArena
- `map_semantic_type()` في المسار الكانوني
- `TypeInterner` في المسار الكانوني
- `TypeContext::new_with_interner()` في المسار الكانوني
- إنشاء `TypeId(...)` يدويًا
- أي مخزن موازٍ للأنواع

### المراحل (Implementation Phases)

| المرحلة | الوصف | الحالة |
|---------|--------|--------|
| **A1.0** | `CompilerTypeId` طبقة إيضاح | ✅ |
| **A1.0.5** | واجهات TypeContext تستخدم `CompilerTypeId` | ✅ |
| **A1.1** | `CompilerTypeId = semantic_arena::TypeId` | ✅ |
| **A1.2** | `mir::TypeId` أصبح `pub(crate)` | ✅ |
| **INV-14** | اختبار الهوية الكانونية | ✅ |
| **A2.1** | TypeContext للقراءة فقط | ✅ |
| **A2.2** | عداد التخصيص (AtomicU64) | ✅ |
| **A2.3** | TypeProperties → SemanticArena | ✅ |
| **A2.3.5** | INV-15: TypeInterner حُذف | ✅ |
| **A2.3.6** | دليل التخصيص الصفرى (Zero Allocation) | ✅ |
| **A2.4** | حذف TypeInterner | ✅ |
| **A2.5** | تنظيف الكود الميت | ✅ |

### الضمانات (Guarantees)

| الضمان | الآلية |
|--------|--------|
| لا يوجد `intern_type()` في المسار الكانوني | Architecture CI: `canonical_type_flow_kpi` |
| لا يوجد `TypeInterner` في الكود | INV-15: `inv15_typeinterner_is_query_facade` |
| الهوية واحدة فقط | INV-14: `inv14_canonical_public_type_identity` |
| TypeProperties مصدر واحد | INV-09: `inv09_no_new_shahin_type_storage` |
| لا يوجد وصول مباشر للمخزن | INV-08: `inv08_no_direct_node_types_access` |

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|----------|
| الاحتفاظ بـ TypeInterner كـ Cache | ي добавляет التعقيد بدون فائدة في المسار الكانوني |
| نقل TypeId إلى MIR | ي相反 مع مبدأ المصدر الواحد |
| دمج TypeInterner مع SemanticArena | لا يزال يحتفظ بـ dual ownership |

### النتائج (Consequences)

**إيجابية:**
- مصدر واحد للهوية النوعية
- مصدر واحد للمعرفة الدلالية
- لا توجد نسخ مكررة
- Architecture CI يمنع التراجع المعماري
- قاعدة صلبة لـ Generics و Borrow Checker

**سلبية:**
- الطرق القديمة (AstToMir) تحتاج ترحيل
- بعض اختبارات الوحدات القديمة تحتاج تحديث

### المراجع (References)

- `src/type_id.rs` — `CompilerTypeId` التعريف
- `src/semantic_arena.rs` — `TypeId` المصدر الوحيد
- `src/type_context.rs` — TypeContext (بدون TypeInterner)
- `src/arena_to_mir.rs` — المسار الكانوني
- `tests/architecture/inv_static_common.rs` — اختبارات المعمارية
- `docs/compiler/INVARIANT_REGISTRY.md` — سجل الضمانات

---

## ADR-017: Translation Layers Never Own Semantic Knowledge

**Date**: 2026-07-24
**Status**: Accepted
**Context**: Phase E — AstToMir TypeContext Elimination

### القاعدة (Rule)

```
Translation layers may cache.
Translation layers may adapt.
Translation layers may reorder.
Translation layers may NEVER own semantic knowledge.
```

### الشرح (Explanation)

كل مرحلة Translation في المترجم (AstToMir, ArenaToMir, MirToIr, MIR Optimizer, Borrow Checker) تعتمد على `SemanticArena` كمصدر وحيد للمعرفة الدلالية. لا مرحلةTranslation تمتلك مخزن Types مستقلاً.

**ما يُسمح:**
- الاحتفاظ بـ `HashMap<String, TypeId>` كـ Cache للبحث السريع (AstToMir.named_types)
- تحويل الأنواع بين التمثيلات (ShahinType ↔ ArenaTypeKind)
- إعادة ترتيب الأنواع للأغراض الخاصة (ترتيب أبجدي في init_struct_types)
- الاحتفاظ بـ TypeContext كطبقة Facade مؤقتة أثناء الترحيل

**ما يُمنَع:**
- إنشاء `intern_type()` خارج SemanticArena
- مخزن Types موازٍ مستقل (مثل TypeInterner القديم)
- TypeId محسوبة يدويًا
- أي كود يقول "لدينا تعريف Type الخاص بنا"

### السبب (Rationale)

اكتشاف Phase E أن TypeContext و SemanticArena يمتلكان فضاءي TypeId مختلفين (Different Identity Spaces) أثبت أن أي Translation Layer يمتلك مخزن Types مستقلًا يخلق مشكلة TypeId Mismatch. القاعدة تمنع هذا بالتصميم.

### التطبيق (Application)

| المرحلة | المسموح | الممنوع |
|---------|---------|---------|
| **AstToMir** | Cache للبحث, تحويل أنواع | مخزن Types مستقل |
| **ArenaToMir** | sem_to_mir cache | TypeId مستقلة |
| **MirToIr** | resolve_shahin_type | type_context lookup |
| **MIR Optimizer** | قراءة TypeProperties | إنشاء أنواع جديدة |
| **Borrow Checker** | type_needs_drop | مخزن Types |

### المراجع (References)

- `src/ast_to_mir.rs` — Phase E: ترحيل TypeContext → SemanticArena
- `src/arena_to_mir.rs` — نموذج الامتثال للقاعدة (cache فقط)
- `ADR-016` — Canonical Type System
- INV-TM4 — CI guard على استدعاءات intern_type

---

## ADR-018: Canonical Identity Architecture

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-25 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | دستوري (Constitutional) |
| **النطاق** | جميع أنظمة الهوية في المترجم — حاليًا ومستقبلاً |

> **This ADR is Constitutional.** It does not describe a single decision — it establishes the law that governs every identity system that will ever exist in the Shahin compiler. Any future ADR that introduces a new identity type must comply with this document.

### القاعدة الدستورية (Constitutional Principle)

```
Every compiler identity exists exactly once,
has exactly one authority,
and is observed everywhere else through queries only.
```

---

### 1. Motivation (الدافع)

#### المشكلة التاريخية

خلال بناء نظام الأنواع في Shahin (Campaign 2)، واجهنا مشاكل متكررة نتجت عن غياب قانون موحد للهويات:

**Type Identity Universes:** TypeContext و SemanticArena يمتلكان فضاء TypeId مختلفين. TypeId(3) في TypeContext ≠ TypeId(3) في SemanticArena. Rust لا يمنع هذا خطئًا لأن كلاهما `TypeId(pub usize)`. النتيجة: أخطاء صامتة في indexer.

**Identity Reconstruction:** `map_semantic_type()` أعادت بناء TypeIds من TypeContext إلى SemanticArena، مخلّقة مساحتين للهوية在同一البرنامج.

**Duplicate Storage:** TypeInterner و TypeContext و SemanticArena — ثلاثة مخازن لنفس المعلومة.

**Invariant Impossibility:** لا يمكن إثبات أن "كل TypeId يأتي من SemanticArena" عندما يوجد 87 نقطة دخول TypeContext موزعة على 4 ملفات.

**Growth Blocker:** Borrow Checker، Generics، Trait Solver — كلها تحتاج هويات جديدة (LifetimeId, RegionId, GenericId). بدون قانون موحد، سنكرر نفس المشكلة لكل هوية جديدة.

#### الحل

القانون الدستوري: **Producer واحد، Owner واحد، Query فقط.**

هذا القانون ثابت. لا يتغير مع تطور المترجم. يطبق على TypeId اليوم، وعلى BorrowId غداً.

---

### 2. Identity Definition (تعريف الهوية)

#### التعريف العام

**Identity** هي مرجع مستقر عبر المترجم بأكمله، يمثل كيانًا منطقيًا واحدًا.

```
An Identity is a compiler-wide stable reference
representing one logical entity.
```

الهوية ليست الكيان نفسه — إنها **المعرّف** الذي يشير إلى الكيان. الكيان قد يتغير (يُ updates metadata)، لكن الهوية تبقى.

#### أمثلة حالية

| الهوية | الكيان المنطقي | المخزن الحالي |
|--------|----------------|---------------|
| **TypeId** | نوع في نظام الأنواع | SemanticArena |
| **StructId** | تعريف struct | SemanticArena (عبر TypeId) |
| **FunctionId** | تعريف دالة | SemanticArena (عبر TypeId) |
| **EnumId** | تعريف enum | SemanticArena (عبر TypeId) |
| **NodeId** | عقدة AST | AstArena |
| **SymbolId** | نص مُوحّد | InternPool |
| **Span** | موقع في المصدر | SpanTable |
| **LocalId** | متغير محلي في MIR | MirFunction |
| **BlockId** | كتلة أساسية في MIR | MirFunction |

#### أمثلة مستقبلية

| الهوية | الكيان المنطقي | متى نحتاجها |
|--------|----------------|-------------|
| **LifetimeId** | حياة (lifetime) | Borrow Checker كامل |
| **RegionId** | منطقة (region) | Polonius integration |
| **GenericId** | مُعامَل عام (generic parameter) | Monomorphization |
| **TraitId** | تعريف trait | Trait Solver |
| **ConstraintId** | قيد استنتاج | Type Inference Engine |
| **ModuleId** | وحدة (module) | Self-hosting |
| **PackageId** | حزمة (package) | Self-hosting |
| **MacroId** | ماكرو | Macro expansion |
| **InferenceVarId** | متغير استنتاج | Type Inference Engine |

---

### 3. Canonical Identity Rules (القواعد الدستورية)

هذه **ثماني قواعد** لا يمكن كسرها. كل قاعدة ملزمة لكل هوية في المترجم.

#### Rule 1 — Single Producer

**كل هوية لها منشئ (Producer) واحد فقط.**

```
TypeId      → SemanticArena
NodeId      → AstArena
SymbolId    → InternPool
LocalId     → MirFunction (during lowering)
BlockId     → MirFunction (during lowering)
```

لا يجوز لأي وحدة أخرى أن تندرج بنفس الهوية. إذا أردت هوية جديدة، حدد الـ Producer أولاً.

#### Rule 2 — Single Owner

**كل هوية لها مالك (Owner) واحد فقط.**

الـ Owner هو الجهة التي تملك المخزن (storage) وتوفر واجهة الاستعلام. قد يكون الـ Owner هو الـ Producer نفسه، أو كيان مختلف يمتلك المخزن.

```
TypeId  → Producer: SemanticArena | Owner: SemanticArena
NodeId  → Producer: AstArena      | Owner: AstArena
SymbolId → Producer: InternPool   | Owner: InternPool
```

#### Rule 3 — No Identity Reconstruction

**لا يجوز إعادة بناء الهوية من تمثيل آخر.**

```
// FORBIDDEN
let type_id = TypeId(other_arena.lookup(x).0);  // renumbering
let type_id = TypeId::from_shahin_type(ty);       // synthesis
map_semantic_type(id, other_arena);                // reconstruction
```

الهوية المُنشأة في SemanticArena تبقى في SemanticArena. لا تُنقل إلى TypeContext ثم تُعاد إلى SemanticArena.

#### Rule 4 — Identity is Immutable

**الهوية بعد إنشائها لا تتغير.**

`TypeId(5)` هو `TypeId(5)` دائماً. لا يُعاد تسميته (renumbered)، لا يُحذف (deleted)، لا يُعاد تعيينه (reassigned).

#### Rule 5 — Identity is Never Renumbered

**فهرس الهوية لا يتغير أبداً.**

```
// SemanticArena: TypeId(3) always points to the same ArenaTypeKind
// If the arena is rebuilt, the SAME TypeId(3) must map to the SAME type
```

هذا يعني أن الـ Arena لا يمكن أن يُعيد ترقيم الهويات عند الإضافة. الإضافة append-only.

#### Rule 6 — Identity is Append-Only

**الهويات تُضاف فقط. لا تُحذف. لا تُعدّ ترتيبها.**

```
// ALLOWED
arena.intern_type(kind)  → returns new TypeId

// FORBIDDEN
arena.remove_type(id)    → NEVER
arena.renumber()         → NEVER
arena.compact()          → NEVER
```

#### Rule 7 — Identity is Globally Unique

**لا توجد هويتان متطابقتان في مخازن مختلفة يشاران إلى كيانين مختلفين.**

إذا كان `TypeId(3)` في SemanticArena يشير إلى `Number`، فإن `TypeId(3)` في TypeContext (لو وُجد) لا يجوز أن يشير إلى `Struct("Point")`. هذا ما حصل في Phase E — ولهذا السبب نفرض مساحة هوية واحدة.

#### Rule 8 — Consumers Query Only

**الاستهلاك (Query) فقط. لا إنشاء. لا تعديل. لا نسخ.**

```rust
// ALLOWED
let ty = semantic.type_of(id);
let name = semantic.struct_name(id);
let fields = semantic.get_struct_fields(id);

// FORBIDDEN
semantic.set_type(id, new_kind);  // mutation
let id_copy = id;                  // copy (trivially allowed but meaningless)
```

#### Rule 9 — Identity Independence (استقلالية الهوية)

**الهوية لا تعتمد على بنية التخزين (Storage Independence).**

```
Identity ≠ Storage

TypeId(5) هو TypeId(5)
whether backed by Vec, SlotMap, Arena, or IndexMap
```

الهوية هي المعرّف المنطقي. التخزين هو التفاصيل التنفيذية. لا يجوز لأي Consumer أن يعرف كيف يتم تخزين الهوية — فقط如何 يقرأها.

```
// ALLOWED
let kind = arena.type_of(id);           // read via API
let fields = arena.get_struct_fields(id); // read via API

// FORBIDDEN
let raw = &arena.types[id.0];           // direct Vec access
let slot = arena.slots.get(id.0);       // storage-specific access
```

**السبب:** إذا تغير التخزين (مثلاً من `Vec` إلى `SlotMap`)، لا يجب أن يتغير أي Consumer. هذا يمنع إعادة كتابة نصف المترجم عند تحسين التخزين.

**التطبيق:**
- SemanticArena: `Vec<ArenaTypeKind>` → قد يصبح `SlotMap<ArenaTypeKind>` مستقبلاً
- AstArena: `Vec<Node>` → قد يصبح `Arena<Node>` مستقبلاً
- لا Consumer يعرف الفرق

---

### 4. Identity Lifecycle (دورة حياة الهوية)

```
    ┌──────────┐
    │  CREATE   │  Producer allocates new identity
    └────┬─────┘
         │
         ▼
    ┌──────────┐
    │ REGISTER  │  Identity stored in Owner's storage
    └────┬─────┘
         │
         ▼
    ┌──────────┐
    │  FREEZE   │  Identity becomes immutable, visible to all consumers
    └────┬─────┘
         │
         ▼
    ┌──────────┐
    │   QUERY   │  Consumers read via Owner's query API only
    └────┬─────┘
         │
         ▼
    ┌──────────┐
    │  DESTROY  │  Compiler shutdown only. Never during compilation.
    └──────────┘
```

**ملاحظات:**
- `FREEZE` و `REGISTER` قد يكونان نفس الخطوة (عند `intern_type()`)
- `DESTROY` لا يحدث أثناء التجميع — الـ Arena تُدمّر تلقائياً عند انتهاء البرنامج
- لا توجد مرحلة `UPDATE` — الهوية immutable

---

### 5. Ownership Matrix (مصفوفة الملكية)

#### الحالية (2026-07)

| Identity | Producer | Owner | Storage | Invariant |
|----------|----------|-------|---------|-----------|
| **TypeId** | SemanticArena | SemanticArena | `Vec<ArenaTypeKind>` | INV-10, INV-14, INV-16 |
| **NodeId** | AstArena | AstArena | `Vec<Node>` | INV-P1 |
| **SymbolId** | InternPool | InternPool | `Vec<String>` | — |
| **Span** | SpanTable | SpanTable | `Vec<SpanEntry>` | — |
| **LocalId** | MirFunction | MirFunction | `Vec<LocalDecl>` | INV-M1 |
| **BlockId** | MirFunction | MirFunction | `Vec<BasicBlock>` | INV-M2 |

#### المستقبلية (Future)

| Identity | Producer | Owner | متى |
|----------|----------|-------|-----|
| **LifetimeId** | LifetimeArena | LifetimeArena | Borrow Checker |
| **RegionId** | RegionArena | RegionArena | Polonius |
| **GenericId** | GenericArena | GenericArena | Generics |
| **TraitId** | TraitArena | TraitArena | Trait Solver |
| **ConstraintId** | InferenceEngine | InferenceEngine | Type Inference |
| **InferenceVarId** | InferenceEngine | InferenceEngine | Type Inference |
| **ModuleId** | ModuleSystem | ModuleSystem | Self-hosting |
| **PackageId** | PackageSystem | PackageSystem | Self-hosting |
| **MacroId** | MacroExpander | MacroExpander | Macros |

---

### 6. Allowed Operations (العمليات المسموحة والمحظورة)

#### ✅ مسموح (Query Path)

```rust
// Read by identity
let kind = arena.lookup_type_by_id(id);        // TypeId → ArenaTypeKind
let name = arena.struct_name(id);               // TypeId → String
let fields = arena.get_struct_fields(id);       // TypeId → Vec<(SymbolId, TypeId)>

// Search
let id = arena.find_type_id_by_kind(&kind);     // ArenaTypeKind → Option<TypeId>
let id = arena.lookup_type_id_by_name(name);    // &str → Option<TypeId>

// Iterate
for kind in arena.types() { ... }               // &ArenaTypeKind

// Check existence
let exists = arena.contains(id);                // bool
```

#### ❌ محظورة (Forbidden)

```rust
// Creating identities outside Producer
let id = TypeId::new();                          // FORBIDDEN
let id = TypeId(42);                             // FORBIDDEN (synthesis)
let id = TypeId(other_arena.lookup(x).0);        // FORBIDDEN (renumbering)

// Cloning registries
let backup = arena.clone();                      // FORBIDDEN (duplicate registry)
let snapshot = arena.snapshot();                 // FORBIDDEN (state duplication)

// Mutating stored identities
arena.set_type(id, new_kind);                    // FORBIDDEN
arena.remove(id);                                // FORBIDDEN
arena.renumber(old, new);                        // FORBIDDEN
arena.compact();                                 // FORBIDDEN
```

---

### 7. CI Enforcement (الإنفاذ الآلي)

كل قاعدة دستورية يقابلها Invariant و Architecture CI test:

| القاعدة | Invariant | CI Test |
|---------|-----------|---------|
| Single Producer | INV-16 | `inv16_canonical_type_identity_authority` |
| Single Owner | INV-10, INV-14 | `inv10_single_allocation`, `inv14_canonical_public_type_identity` |
| No Reconstruction | INV-11 | `inv11_no_type_reconstruction` |
| Immutable | INV-15 | `inv15_typeinterner_is_deleted` |
| Append-Only | INV-06 | `inv06_append_replace_only` |
| Globally Unique | INV-TM2 | `typed_mir_type_consistency_validator` |
| Query Only | INV-08 | `inv08_no_storage_exposure` |

**القاعدة:** لا تُقبل هوية جديدة في المشروع بدون:
1. Invariant واحد على الأقل يحميها
2. Architecture CI test يثبتها
3. سطر واحد في Ownership Matrix

---

### 8. Future Expansion (التوسع المستقبلي)

هذا ADR يُطبق على **أي نظام هويات** سيظهر في Shahin مستقبلاً. القواعد الثمانية ثابتة. فقط Ownership Matrix يتوسع.

#### أنظمة هوية قريبة

```
Borrow Checker:
  BorrowId      → Producer: BorrowChecker | Owner: BorrowChecker
  LifetimeId    → Producer: LifetimeArena | Owner: LifetimeArena
  RegionId      → Producer: RegionArena   | Owner: RegionArena

Generics:
  GenericId     → Producer: GenericArena  | Owner: GenericArena
  ConstraintId  → Producer: InferenceEngine | Owner: InferenceEngine

Trait System:
  TraitId       → Producer: TraitArena    | Owner: TraitArena
  ImplId        → Producer: TraitArena    | Owner: TraitArena
```

#### أنظمة هوية بعيدة

```
Self-hosting:
  ModuleId      → Producer: ModuleSystem  | Owner: ModuleSystem
  PackageId     → Producer: PackageSystem | Owner: PackageSystem
  CrateId       → Producer: CrateSystem   | Owner: CrateSystem

Macro System:
  MacroId       → Producer: MacroExpander | Owner: MacroExpander

Diagnostics:
  DiagnosticId  → Producer: DiagnosticEngine | Owner: DiagnosticEngine
```

---

### 9. Identity Evolution Policy (سياسة تطور الهويات)

أي مطور يريد إضافة هوية جديدة **يجب أن يجيب عن هذه الأسئلة** قبل كتابة أي كود:

| # | السؤال | الجواب المطلوب |
|---|--------|----------------|
| 1 | ما هو الكيان المنطقي الذي تمثله هذه الهوية؟ | وصف واضح |
| 2 | من هو الـ Producer؟ | ملف + وظيفة محددة |
| 3 | من هو الـ Owner؟ | مخزن + واجهة API |
| 4 | أين يتم الإنشاء؟ (أي سطر في أي ملف) | محدّد |
| 5 | هل يمكن إعادة الإنشاء؟ | نعم/لا + السبب |
| 6 | من يقرأها؟ (الـ Consumers) | قائمة الملفات |
| 7 | من يمنع من تعديلها؟ | Invariant number |
| 8 | ما هو اختبار Architecture CI؟ | اسم الاختبار |
| 9 | ما هو Invariant الذي يحميها؟ | INV-XX |
| 10 | هل تتطلب Ownership Matrix سطرًا جديدًا؟ | نعم/لا |

**إذا لم تُجب عن جميع الأسئلة، فلا تُقبل الهوية الجديدة.**

---

### 9.5 Identity Review Checklist (قائمة مراجعة الهويات)

**إلزامي لكل PR يضيف هوية جديدة.** يجب إكمال هذا الجدول وتقديمه مع الـ PR. أي خلية فارغة = PR مرفوض.

| # | المعيار | نعم | لا | ملاحظات |
|---|---------|-----|----|---------| 
| 1 | يوجد Producer واحد ومحدد (ملف + سطر) | □ | □ | |
| 2 | يوجد Owner واحد ومحدد (مخزن + API) | □ | □ | |
| 3 | يوجد Registration واحدة فقط (لا مخازن مكررة) | □ | □ | |
| 4 | الهوية immutable بعد الإنشاء | □ | □ | |
| 5 | الهوية append-only (لا renumber, لا remove) | □ | □ | |
| 6 | يوجد Query API فقط (لا write من المستهلكين) | □ | □ | |
| 7 | يوجد Invariant واحد على الأقل يحميها | □ | □ | INV-XX: ____________ |
| 8 | يوجد Architecture CI test يثبتها | □ | □ | test name: ____________ |
| 9 | لا يوجد Duplicate Storage (مخزن واحد فقط) | □ | □ | |
| 10 | لا يوجد Reconstruction (لا تحويل من/to هوية أخرى) | □ | □ | |
| 11 | لا يوجد Raw Access (لا *const, لا transmute) | □ | □ | |
| 12 | Ownership Matrix محدّثة | □ | □ | سطر جديد: ____________ |
| 13 | الهوية مستقلة عن التخزين (Storage Independence) | □ | □ | Rule 9 |

**الإجبار:** هذا الجدول **إلزامي**. لا يُقبل PR بدون إكمال جميع الخلايا. المراجع (Reviewer) مسؤول عن التحقق.

---

### 10. Historical Evidence (الدليل التاريخي)

هذا ADR ليس نظريًا. كل قاعدة نشأت من مشاكل حقيقية واجهناها:

| القاعدة | المشكلة التاريخية | الحل |
|---------|-------------------|------|
| Single Producer | TypeContext + SemanticArena = مساحتان للهوية | INV-16: SemanticArena هو Producer الوحيد |
| Single Owner | TypeInterner + TypeContext + SemanticArena = 3 مخازن | INV-15: TypeInterner حُذف. TypeContext قيد الإزالة |
| No Reconstruction | `map_semantic_type()` أعادت بناء TypeIds | INV-11: لا إعادة بناء |
| Immutable | `TypeContext.intern_type()` لا ي deduplicate | INV-10: مساحة واحدة، dedup تلقائي |
| Append-Only | TypeContext يُعيد ترتيب المخزن | INV-06: append/replace فقط |
| Globally Unique | TypeId(3) في TC ≠ TypeId(3) في SA | INV-16 + أداة E3.0 Identity Audit |
| Query Only | `nll.rs` يقرأ TypeContext مباشرة | القاعدة: استعلام فقط من Owner |

---

### المراجع (References)

- `ADR-016` — Canonical Type System
- `ADR-017` — Translation Layers Never Own Semantic Knowledge
- `ADR-019` — Canonical InternPool Ownership
- `INV-10` — Canonical Type Identity — Single Allocation
- `INV-11` — No Type Reconstruction
- `INV-14` — Canonical Public Type Identity
- `INV-15` — TypeInterner Is Deleted
- `INV-16` — Canonical Type Identity Authority
- `INV-TM2` — Type Consistency Validation
- `docs/compiler/INVARIANT_REGISTRY.md` — سجل الضمانات (v2.6)
- `src/semantic_arena.rs` — TypeId Producer و Owner الوحيد
- `src/type_context.rs` — قيد الإزالة (E3.2→E4)

---

## ADR-019: Canonical InternPool Ownership

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-25 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | بسيط (Standard) |

> **ADR-019 يحدد مالك InternPool وقواعد الوصول.** هذا ADR يحل العقدة الحقيقية التي تمنع إزالة TypeContext.

### الأسئلة الأربعة

#### 1. من يملك InternPool؟

| الوقت | المالك | المبرر |
|-------|--------|--------|
| اليوم | **غير محدد** | AstToMir يحصل على `&InternPool` كمرجع مشترك. لا يوجد مالك واضح. |
| غداً | **SemanticArena** | InternPool يصبح حقلًا داخل SemanticArena. لا يُنشأ pool منفصل. |

**السبب:** عندما يملك SemanticArena الـ pool، يمكنه تسجيل الرموز الجديدة أثناء `intern_shahin_type` دون الحاجة إلى `&mut InternPool` منفصل.

#### 2. من يحق له التسجيل (Intern) في_pool؟

| الوقت | المسموح | المبرر |
|-------|---------|--------|
| اليوم | SemanticArena + AstToMir + TypeContext + semantic visitor | 4 أماكن مختلفة |
| غداً | **SemanticArena فقط** | Single Producer Rule (ADR-018 Rule 1) |

#### 3. من يقرأ من_pool؟

| المكون | القراءة | السبب |
|--------|---------|-------|
| SemanticArena | `pool.lookup()` | تحويل SymbolId → String |
| AstToMir | `pool.get()` | تحويل SymbolId → String |
| arena_to_mir | `pool.get()` | تحويل SymbolId → String |
| mir_to_ir | لا يقرأ | يعمل مع TypeIds فقط |

**القاعدة:** الجميع يقرأ. لا أحد يكتب إلا SemanticArena.

#### 4. متى يصبح_pool immutable؟

```
Semantic Analysis phase
        │
        ▼
InternPool is MUTABLE (registration phase)
        │
        ▼
Lowering phase begins (AstToMir)
        │
        ▼
InternPool becomes IMMUTABLE (read-only)
```

**القاعدة:** بعد انتهاء التحليل الدلالي، لا يوجد تسجيل جديد. الـ pool يصبح للقراءة فقط.

### الخطة التنفيذية

```
Phase 1: Move InternPool into SemanticArena
         SemanticArena { pool: InternPool, ... }
         
Phase 2: AstToMir reads pool from SemanticArena
         self.semantic.pool().lookup(id)

Phase 3: Remove TC fallback in intern_type
         All creation through SA only

Phase 4: Delete TypeContext
         type_context field removed
```

### المراجع

- `ADR-018` — Canonical Identity Architecture (Rule 1: Single Producer)
- `INV-16` — Canonical Type Identity Authority
- `src/semantic_arena.rs` — `pool: Option<*const InternPool>` (current: raw pointer)
- `src/ast_to_mir.rs` — `pool: Option<&'a InternPool>` (current: shared reference)

---

## ADR-020: Roadmap Renumbering — Generics قبل Specialization

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-31 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

> **ADR-020 يعيد ترقيم مراحل خارطة الطريق لتعكس الواقع المنفَّذ.** خلال التنفيذ، تبيّن أن Generic Functions & Full Monomorphization شرط مسبق (Prerequisite) لـ Specialization، وليس بعدها.

### السياق (Context)

الوثائق المرجعية (ROADMAP.md, architecture.md) كانت تحدد:

```
I8 = Specialization
I9 = Dynamic Dispatch
```

لكن العمل الفعلي المنفَّذ — والمُختبَر عبر 876 اختبارًا ناجحًا — كان:

```
I8 = Generic Functions & Full Monomorphization ✅
```

أي أن العمل الذي أُنجز حمل الرقم I8، بينما كانت الوثائق تعني بـ I8 ميزة مختلفة (Specialization). هذا التعارض يجعل تتبع التاريخ صعبًا: رسائل الـ commit، ADRs، ملفات الـ invariants، وتقارير التقدم تشير جميعها إلى الأرقام الفعلية.

**السبب المعماري:** Specialization يتطلب Monomorphization مستقرًا (حل الأنواع وإزالة التكرار وتحديد الترتيب) قبل أن يمكن تحديد أي impl "أكثر تخصصًا". الاعتماد الحقيقي:

```
Generics/Monomorphization → Coherence → Specialization
```

لذلك كان تسلسل العمل الفعلي (I8 = Generics) هو الصحيح معماريًا، والوثائق كانت متأخرة.

### القرار (Decision)

تحديث خارطة الطريق لتعكس الواقع المنفَّذ. الترقيم الجديد:

| المرحلة | المحتوى | الحالة |
|---------|---------|--------|
| I6 | Traits | ✅ مغلقة |
| I6.5 | Hardening (ProgressGuard, Monomorphization Audit, Diagnostics) | ✅ مغلقة |
| I7 | Const Generics — `Array<T, N>` والدعم الثابت | ✅ مغلقة |
| I8 | Generic Functions & Full Monomorphization | ✅ مغلقة |
| I9 | Specialization — Default Impl Override مع التخصص | 📋 القادمة |
| I10 | Dynamic Dispatch — trait objects و vtables | 📋 مخطط |
| I11 | Modules / Packages | 📋 مخطط |
| I12 | Self-host Polishing / Beta | 📋 مخطط |

**لا تُعاد تسمية المراجع التاريخية الموجودة** (commits, ADRs, invariants, الاختبارات). تُترك كما هي للحفاظ على الاتساق التاريخي.

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|-----------|
| إعادة تسمية العمل المنجز ليجبر I8 = Specialization | يستلزم تعديل جميع الوثائق وأسماء المراحل وADRs وملفات الـ invariants وسجلات التقدم والإشارات داخل الكود. لا يضيف أي قيمة تقنية، ويكسر تتبع التاريخ. |
| إبقاء الوثائق كما هي دون توثيق التعارض | مستقبلاً سيعود أي مطور (أو كود) إلى وثيقة قديمة تقول شيئًا مختلفًا عن الواقع، فيصبح تتبع المشروع مستحيلًا بدون سبب موثق. |

### النتائج (Consequences)

- **إيجابي:** أرقام المراحل تعكس ما نُفِّذ فعلًا. تتبع التاريخ (commits, docs, ADRs) يبقى متسقًا.
- **إيجابي:** تسلسل الاعتماد الحقيقي (Generics قبل Specialization) موثَّق رسميًا.
- **سلبي:** وثائق قديمة (قبل هذا ADR) ستبقى تحمل الترقيم القديم — لكن هذا مقبول لأن ADR-020 يوثق السبب.

### المراجع

- `docs/compiler/decisions/ROADMAP.md` — خارطة الطريق الهندسية (محدّثة وفق هذا ADR)
- `docs/compiler/architecture.md` — جدول Roadmap (محدّث وفق هذا ADR)
- `docs/compiler/i5.0-architecture-review.md` — قرار Q4: Specialization مؤجل حتى ما بعد Phase 8 (تحقق)
- `docs/compiler/performance-baseline.md` — اختبارات I8: 876 ناجحة، 0 فاشلة

---

## ADR-021: Versioning Policy — الأرقام تعبّر عن مراحل معمارية

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-31 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

> **ADR-021 يربط أرقام الإصدارات بالمراحل المعمارية** بحيث يكون كل Tag معبّرًا عن إنجاز هندسي حقيقي، وليس مجرد رقم.

### السياق (Context)

مع إطلاق `v0.6.0` كـ **Architecture Epoch** (I6 → I9.1، 880 اختبارًا ناجحًا)، أصبحت الـ Tags نقاط مرجعية يعتمد عليها `git bisect` والرجوع الآمن. بدون سياسة صريحة، قد تُستخدم أرقام الـ patch لإضافة ميزات، فيختلط الإصلاح بالتطوير ويصبح من المستحيل معرفة أي إصدار "مستقر وظيفيًا".

### القرار (Decision)

| الإصدار | المحتوى |
|---------|---------|
| v0.6.x | **إصلاحات أخطاء فقط** فوق حقبة v0.6.0 — لا ميزات جديدة |
| v0.7.0 | **اكتمال Specialization** (I9 بالكامل) |
| v0.8.0 | **Dynamic Dispatch / Object Safety** (I10) |
| v1.0.0 | أول إصدار يُعتبر **مستقرًا للاستخدام** |

القواعد:

- **رقم minor (0.x.0)** يتقدم فقط عند اكتمال مرحلة معمارية من ADR-020.
- **رقم patch (0.0.x)** مخصص لإصلاحات الأخطاء على إصدار minor مستقر.
- أي إصدار minor جديد يستند إلى الـ Tag السابق كمرجع — لا يتقدم الـ minor قبل إغلاق المرحلة واختباراتها كاملة.
- ترتبط المراحل (I6 → I12) بخريطة الطريق في `ROADMAP.md` و`ARCHITECTURE_DASHBOARD.md`.

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|-----------|
| أرقام حسب التاريخ | لا تعبّر عن المحتوى الهندسي؛ يصعب معرفة ما يتغير بين إصدارين |
| ميزات جديدة في الإصدارات patch | يكسر مفهوم "إصدار مستقر للإصلاح فقط"، ويصعّب استهداف bug-fix منفصل |
| نظام متواصل (rolling) بدون Tags | يفقد ميزة الرجوع إلى حالة معمارية معروفة (نقطة أساس `git bisect`) |

### النتائج (Consequences)

- **إيجابي:** الـ Tags تصبح خريطة معمارية — `git log --oneline --decorate` يروي قصة المشروع.
- **إيجابي:** `v0.6.x` يمنح مجالًا آمنًا لإصلاح أخطاء الحقبة دون مخاطرة الميزات.
- **سلبي:** أي ميزة تكتمل في منتصف مسار minor تنتظر حتى اكتمال مرحلتها المعمارية كاملة.

### المراجع

- `docs/compiler/decisions/ROADMAP.md` — خارطة الطريق الهندسية (جدول المراحل)
- `docs/compiler/ARCHITECTURE_DASHBOARD.md` — لوحة تتبع المراحل
- `docs/compiler/specialization-candidate-ranking.md` — تصميم I9.2 (يحدد اكتمال v0.7.0)
- `v0.6.0` — Tag لحقبة I6 → I9.1

## ADR-022: نطاق I9.2 — بنية المرشحين بلا تغيير نحو (Scope of I9.2)

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-31 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

> **ADR-022 يحدد نطاق I9.2 إلى بنية المرشحين (Candidate Pipeline) فقط، ويفصل القدرات التخصصية الجديدة (generic/blanket impls) في I9.3** بوصفها ميزة مستقلة تتطلب تعديل النحو.

### السياق (Context)

يحدد `specialization-candidate-ranking.md` ترتيب المرشحين من Rank 1 إلى 6. تدقيق `i9-2-impl-selection-audit.md` أظهر أن:
- `TraitImplRegistry` الحالي يخزن **impl واحد فقط لكل زوج (trait, type)** — لا يوجد تسجيل لأكثر من impl ولا impls عامة.
- النحو الحالي (`parse_impl_trait_statement`) يقبل فقط `Identifier | Type` كهدف — **لا يوجد** شرط `حيث` (bounds) على الـ impl.
- خطأ واحد `resolve_trait_bound_call` — بحث بالمفتاح الدقيق وإرجاع أول تطابق.

إضافة قدرات جديدة (generic impls, bounds) الآن تعني تعديل Grammar 1.0 — وهو مجمّد بموجب ADR-009 ويتطلب اعتمادًا معماريًا واختبارات نحو واسعة.

### القرار (Decision)

**I9.2 = Architecture Refactor فقط (Phase A):**

1. **`TraitImplRegistry` مجمّد (Frozen)** — يبقى `trait → type → methods`؛ أي تغيير في بنيته لاحقًا يكون خارج نطاق I9.2.
2. تُبنى طبقة **`CandidateProvider`** فوق الـ registry دون تغييره: `RegistryCandidateProvider` (Rank 1)، `DefaultCandidateProvider` (Rank 5)، `CompositeProvider` (دمج المصادر).
3. **Phase A سلوكي-محافظ (behavior-preserving)**: المصادر الحالية تُعيد 0..=1 مرشح — لا توجد حالات Ambiguous جديدة في البرامج الحالية.
4. المرشحات العامة (Ranks 2/3/4) تصبح **I9.3 Generic Impl Support** — ميزة مستقلة:
   - تتطلب تعديل Grammar 1.0 بشرط `حيث` على الـ impl (أمر معماري بموجب ADR-009).
   - تتطلب توسيع الـ registry لتسجيل أكثر من impl لكل (trait, type).
   - تستفيد من بنية المرشحين التي بُنيت في Phase A دون إعادة تصميم.
5. `select_winner` يرفض التعادل في نفس الـ Rank بـ **Ambiguous** — لم يعد يُسمح بـ "أول مرشح يصل".
6. تحديد الحتمية: الترتيب = Rank ثم `declared_at` (ترتيب الإعلان) ثم `mir_name` (معيار حاسم نهائي).

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|-----------|
| تضمين generic impls في I9.2 | يفتح النحو المجمد (ADR-009) ويضاعف حجم التغيير؛ يصعب مراجعة بنية المرشحين بمعزل |
| إعادة هيكلة `TraitImplRegistry` الآن | كسر العزل (isolation)؛ يخلط refactor مع ميزة جديدة في نفس المراجعة |
| ترقية `resolve_trait_bound_call` مباشرة (بدون طبقة مزودين) | لا يوجد نمط تمديد: كل مصدر جديد يتطلب تعديل الدالة نفسها |
| Ambiguous يختار "أول مرشح" | يكسر معيار القبول 2 (Ambiguous → Coherence) ويخفي أخطاء المستخدم |

### النتائج (Consequences)

- **إيجابي:** نقطة تمديد واحدة (`CandidateProvider`) لاستقبال I9.3 بمجرد إضافة مزوّد جديد.
- **إيجابي:** `TraitImplRegistry` مجمّد → نطاق المراجعة صغير (ملف واحد `arena_to_mir.rs` أساسًا).
- **إيجابي:** أول خطأ Ambiguous قابل للرصد مع تشخيص موحد فور وصول مزوّد ثانٍ في المستقبل.
- **سلبي:** Ranks 2/3/4 لن تكتمل إلا في I9.3 — v0.7.0 (اكتمال Specialization) يتقدم بعد I9.3.
- **سلبي:** `declared_at` الحالي ثابت (`0`) لكل المرشحين من الـ registry — المعيار الثانوي الفعلي الآن هو `mir_name` حتى يصل تسجيل ترتيب الإعلان في I9.3.

### المراجع

- ADR-009 — Grammar 1.0 (النحو المجمد)
- `docs/compiler/specialization-candidate-ranking.md` — تصميم I9.2 (الجدول الكامل للـ Ranks)
- `docs/compiler/i9-2-impl-selection-audit.md` — التدقيق الذي حفّز هذا القرار
- `docs/compiler/decisions/ROADMAP.md` — I9.3 Generic Impl Support

---

## ADR-023: Canonical Identity Architecture — تحويل المترجم من Name-based إلى Identity-based

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-07-31 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

> **ADR-023 يثبت التحول المعماري من مترجم يعتمد على الأسماء النصية إلى مترجم يعتمد على الهويات الكانونية**، مما يجعل المراحل اللاحقة (Semantic, Trait Resolution, Specialization, MIR) تعمل على SymbolId/TypeId/TraitId/FunctionId فقط، وليس على String names.

### السياق (Context)

قبل هذا القرار، كان المترجم يعتمد على **أسماء نصية (String names)** في عدة مراحل:

1. **Registries تعتمد على String keys:**
   - `TraitRegistry: HashMap<String, Trait>`
   - `TypeRegistry: HashMap<String, Type>`
   - `FunctionRegistry: HashMap<String, Function>`

2. **Semantic يعتمد على lookup:**
   - `resolve_trait_bound_call()` يبحث بالاسم في كل مرة
   - لا يوجد SymbolId ثابت للكيانات الدلالية

3. **File layout يؤثر على resolution:**
   - نقل تعريف بين ملفات قد يغير الهوية
   - لا يوجد فصل واضح بين Module و File

4. **لا يوجد owner واحد للهوية:**
   - كل Registry يملك هوياته بشكل مستقل
   - لا يوجد CanonicalSymbolTable كمصدر وحيد للحقيقة

### القرار (Decision)

اعتماد **Canonical Identity Architecture**:

```
CanonicalSymbolTable (Owner of Identity)
  ├── SymbolId
  ├── TypeId
  ├── TraitId
  ├── FunctionId
  ├── ModuleId
  └── PackageId
```

**المبادئ الأساسية:**

1. **CanonicalSymbolTable هو المصدر الوحيد للهوية** — لا Registry يملك هوية مستقلة
2. **بعد Name Resolution، المترجم لا يفكر في الأسماء** — جميع المراحل اللاحقة تعمل على SymbolId فقط
3. **Registries هي Views فوق CanonicalSymbolTable** — ليست مالكي الهوية
4. **SymbolId فريد داخل Compilation Session** — لكن ليس ABI ثابت (future: StableSymbolHash)

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|-----------|
| البقاء على String keys في Registries | يعيد مشكلة repeated lookups و file system coupling |
| كل Registry يملك هوياته الخاصة | يخلق ازدواجية ويصعب تتبع الهوية عبر المراحل |
| SymbolId كـ ABI ثابت | يحد من incremental compilation و cache future |
| File layout يحدد الهوية | يجعل refactoring خطيرًا ويعتمد على نظام الملفات |

### النتائج (Consequences)

**الإيجابيات:**
- ✅ Semantic مستقل عن الملفات (INV-MD7)
- ✅ Trait Resolution أسرع وأكثر ثباتًا (يعمل على TraitId)
- ✅ Specialization يعمل على IDs (INV-MD11)
- ✅ MIR لا يحتاج أسماء نصية (INV-MD8)
- ✅ مستقبلًا Incremental Compilation ممكن
- ✅ IDE tooling أسهل (Symbol queries على IDs)
- ✅ Parallel Compilation ممكن (الهويات مستقلة عن ترتيب التحميل)

**التكلفة:**
- Migration تدريجي للـ Registries (Phase A-D)
- تحديث APIs القديمة (String → SymbolId)
- انتقال من String keys إلى IDs في Trait Resolution, Specialization, MIR
- اختبارات إضافية لضمان INV-MD1..MD11

### تفاصيل التنفيذ

**مراحل Migration (I11.0.1 - I11.0.5):**

- **I11.0.1:** إنشاء CanonicalSymbolTable + SymbolId/TypeId/TraitId/FunctionId/ModuleId/PackageId
- **I11.0.2:** تحويل Registries إلى Views (HashMap<String, Trait> → HashMap<SymbolId, TraitData>)
- **I11.0.3:** بناء Module Graph مع cycle detection
- **I11.0.4:** Import Resolver (Import Path → ModuleId/SymbolId)
- **I11.0.5:** Name Resolver (Identifier → ResolvedSymbol)

**Invariants المرتبطة:**
- INV-MD1: Symbol Identity Independent From Files
- INV-MD2: Import Resolution Is Deterministic
- INV-MD3: Import Order Does Not Affect Semantics
- INV-MD4: No Duplicate Registration Across Modules
- INV-MD5: Import Cycles Detected Before Semantic Analysis
- INV-MD6: File Layout Does Not Define Symbol Identity
- INV-MD7: Semantic Analysis Never Performs Filesystem Lookup
- INV-MD8: Every Identifier Resolves Before Semantic
- INV-MD9: Every Semantic Entity Has One Canonical Identity
- INV-MD10: Registries Never Own Identity
- INV-MD11: Semantic Decisions Use Identities, Not Display Names

### المراجع

- `docs/compiler/i11-symbol-identity-rfc.md` — RFC الكامل لـ I11
- `docs/compiler/INVARIANTS.md` — INV-MD1..MD11
- `docs/compiler/decisions/ROADMAP.md` — I11 milestone

---

## ADR-024: Unified Semantic Identity — Specialized IDs as Views over SymbolId

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-08-01 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

> **ADR-024 يثبت أن جميع الكيانات الدلالية تمتلك SymbolId واحد، وأن TypeId/TraitId/FunctionId هي Views فقط وليست هويات منفصلة.** هذا يمنع تكرار مفهوم الهوية ويضمن أن جميع المراحل اللاحقة تعمل على هوية موحدة.

### السياق (Context)

قبل هذا القرار، كان التصميم المقترح لـ I11.0.2 يتضمن:

```
CanonicalSymbolTable
  ├── SymbolId
  ├── TypeId
  ├── TraitId
  ├── FunctionId
  └── ...
```

هذا يقود إلى مشكلة معمارية:

**هل SymbolId(42) == TraitId(42)؟ أم هما كيانان مختلفان؟**

بدون قرار واضح، قد ينتهي بنا إلى:
- تكرار مفهوم الهوية
- صعوبة في المقارنة بين المراحل
- تعقيد في Trait Resolution و Specialization
- مشاكل في IDE queries و Incremental Compilation

### القرار (Decision)

**كل كيان دلالي يمتلك SymbolId واحد فقط.**

الـ IDs المتخصصة هي **Views** فقط:

```rust
// Base identity
pub struct SymbolId(pub u32);

// Specialized views (newtype wrappers)
pub struct TraitId(SymbolId);
pub struct TypeId(SymbolId);
pub struct FunctionId(SymbolId);
```

**البنية المعمارية:**

```
CanonicalSymbolTable
  └── SymbolId (sole owner of identity)
        ├── Kind::Type → TypeId(View)
        ├── Kind::Trait → TraitId(View)
        ├── Kind::Function → FunctionId(View)
        └── Kind::Constant → ConstantId(View)
```

**المبادئ الأساسية:**

1. **SymbolId هو المالك الوحيد للهوية** — لا TypeId ولا TraitId يملكون هوية مستقلة
2. **الـ IDs المتخصصة هي Views فقط** — TypeId/TraitId/FunctionId هي newtype wrappers حول SymbolId
3. **المقارنة دائمًا عبر SymbolId** — أي مقارنة بين كيانات دلالية تُجرى على SymbolId الأساسي
4. **Registries تخزن SymbolId** — جميع الـ registries تستخدم SymbolId كمفتاح، الـ Views للـ type safety فقط

### البدائل المرفوضة (Rejected Alternatives)

| البديل | سبب الرفض |
|--------|-----------|
| TypeId/TraitId/FunctionId كأنواع منفصلة مع هويات مستقلة | يخلق تكرار في مفهوم الهوية ويصعب المقارنة بين المراحل |
| TraitId يملك هوية مستقلة عن SymbolId | يكسر مبدأ Unified Identity ويجعل Trait Resolution معقدًا |
| استخدام String keys في Registries بشكل دائم | يخالف AP-01 (Identity-Based Compilation) |

### النتائج (Consequences)

**الإيجابيات:**
- ✅ هوية موحدة لجميع الكيانات الدلالية
- ✅ مقارنة بسيطة عبر SymbolId
- ✅ Trait Resolution و Specialization أسهل (نفس الهوية)
- ✅ IDE queries و Incremental Compilation مباشرة (SymbolId lookup)
- ✅ INV-MD12 محقق: Specialized IDs لا تملك الهوية

**التكلفة:**
- إعادة تصميم symbol_identity.rs ليعكس هذا القرار
- تحديث TraitId/TypeId/FunctionId لتكون Views
- تحديث جميع Registries لاستخدام SymbolId كمفتاح

### تفاصيل التنفيذ

**مراحل التحديث:**

1. **تصحيح symbol_identity.rs:**
   - TraitId = newtype wrapper حول SymbolId
   - TypeId = newtype wrapper حول SymbolId (إذا لم يكن كذلك)
   - FunctionId = newtype wrapper حول SymbolId

2. **تحديث CanonicalSymbolTable:**
   - إزالة next_trait_id منفصل (استخدم next_id فقط)
   - register_trait() يُرجع TraitId(SymbolId)

3. **تحديث Registries:**
   - TraitImplRegistry: HashMap<SymbolId, ...>
   - Type Registry: HashMap<SymbolId, ...>
   - Function Registry: HashMap<SymbolId, ...>

**Invariants المرتبطة:**
- INV-MD12: Specialized IDs Never Own Identity
- INV-MD13: Registries Are SymbolId Indexed

### المراجع

- `docs/compiler/i11-symbol-identity-rfc.md` — RFC لـ I11
- `docs/compiler/INVARIANTS.md` — INV-MD1..MD13
- `docs/compiler/decisions/ARCHITECTURE_DECISIONS.md` — ADR-023 (Canonical Identity Architecture)

---

## ADR-026: Dormant Canonical Entity Kinds

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-08-01 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المالك** | فريق المترجم |
| **النوع** | قياسي (Standard) |

### السياق (Context)
أثناء تطبيق المرحلة 4.2C لتهيئة هويات الثوابت (Constants) والمتغيرات العامة، تم اكتشاف أن لغة Shahin حالياً لا تمتلك كيانات دلالية لـ Constants أو Globals (فقط Const Generic Parameters موجودة كجزء من الأنواع/الصفات).
لذا، إضافة `ConstantRegistry` إلى `SemanticArena` سيخلق سجلات وهمية ليس لها منتج (Producer) حقيقي في بناء الجملة الحالي. 
هذا يتناقض مع قاعدة INV-MD10 التي تنص على أن السجلات يجب أن تمثل واقع الكيانات الدلالية بدلاً من الكيانات الافتراضية.

### القرار (Decision)
الـ `CanonicalSymbolTable` مسموح له باحتواء `SymbolKind`s استباقية (Forward-compatible) بدون الحاجة بالضرورة لإنشاء سجلات `SemanticArena` موازية لها.
يتم تنشيط `SymbolKind` وإضافة سجله إلى الأرينا فقط عندما تحتوي اللغة على مسار حقيقي ينتج هذا الكيان.

مثال على التوزيع الحالي:
| SymbolKind | الحالة |
|------------|--------|
| Type | Active |
| Trait | Active |
| Function | Active |
| Module | Active |
| Package | Active |
| Constant | Reserved/Future |

### العواقب (Consequences)
- تم إبقاء `ConstantId` في `CanonicalSymbolTable` كتمهيد مستقبلي.
- لن يتم تلويث `SemanticArena` بسجلات `constant_registry` و `ConstantInfo` غير مستخدمة.
- اختبارات الهوية المتعلقة بالثوابت تم إعادة تسميتها لتعكس أنها تختبر الدعم الاحتياطي المستقبلي (Reserved identity support).


---

## ADR-027: E0.3.5 Legacy API Triage - تثبيت الملكية المعمارية

| الحقل | القيمة |
|--------|--------|
| **التاريخ** | 2026-08-23 |
| **الحالة** | ✅ مقبول (Accepted) |
| **المُقرِّر** | المدير التقني |
| **الأولوية** | P0 |

### السياق (Context)

بعد إغلاق E0.3.2 (سلطة Arena + corpus الفئات) وE0.3.4 (تنظيف مخرجات التصحيح)، ظهرت حاجة لتثبيت رسمي لملكية كل طبقة من طبقات المترجم قبل E0.3.6 (Core Certification). الجرد أثبت أن مسار الإنتاج الفعلي هو: lexer -> parser (AST القديم كواجهة أمامية) -> normalizer -> convert -> Arena -> semantic_arena -> arena_to_mir، وأن الـCLI لا يستخدم st_to_mir إطلاقاً.

هذا التصنيف **ليس عملية حذف**: البنية التحتية legacy لها قيمة مثبتة كـdifferential oracle (كشفت فعلاً أخطاء حقيقية في Arena خلال E0.3.2).

### القرار (Decision)

خمس فئات معتمدة:

| الفئة | الوحدات | الملكية |
|-------|---------|---------|
| **A - Verification** | SemanticAnalyzer (semantic/mod.rs منطق التحليل)، st_to_mir.rs، parity.rs، shadow_mode.rs، egression_harness.rs، certification*، uzzer، determinism | oracle للتحقق التفريقي - **تُحتفظ به ولا يُحذف**؛ "legacy == 0" ليس معيار نجاح |
| **B - Compatibility** (لا تُسمى legacy) | st.rs + parser.rs + lexer.rs + 	oken.rs (عقد الواجهة الأمامية المشترك)، 
ormalizer.rs، مفردات ShahinType/SemanticError المشتركة | عقد كانون مشترك بين المسارين |
| **C - Bridge** | بوابة legacy-oracle في check() + سجلا [E0.3.2 PARITY]، uiltin_registry، 
ame_resolution | انتقالية بشرط تقاعد صريح (أدناه) |
| **D - Obsolete** | استيراد ميت في main.rs لـgenerate_mir_from_program (أُزيل فعلاً) | مستهلكو إنتاج = صفر |
| **E - Duplicate** (مرشحو توحيد مستقبلي فقط) | ShahinType <-> ArenaTypeKind، SemanticError <-> Diagnostic، مسارا lowering | لا دمج الآن؛ بعد تثبيت السلطة |

**شرط تقاعد فئة C:** قلب سلطة check() إلى Arena بعد بناء قناة ErrorCode موحدة (Legacy category <-> Canonical ErrorCode <-> Arena diagnostic). بعدها يتحول SemanticAnalyzer بالكامل إلى فئة A.

**شرط مسبق لأي إزالة مستقبلية لـsemantic/mod.rs:** استخراج المفردات المشتركة (ShahinType, SemanticError, SemanticErrorType) إلى وحدة B-class مستقلة أولاً - الملف يخلط منطق A مع عقود B.

**ABI-GOLDEN-DRIFT (مسجل، غير معالج هنا):** ملفات golden LLVM تتوقع shahin_array_new(i64) بينما الكود الكانوني يصدر shahin_array_new_typed(i64, i64) (مثبت باختبار B.2.1 في lib.rs). المالك: مسار Array ABI / runtime ABI. إعادة توليد goldens تكون certification للعقد الجديد وليس snapshot update، وتحدث في E0.3.6 بعد تثبيت العقد.

### النتائج (Consequences)

- سلطة الإنتاج = Arena حصرياً في CLI؛ check() يبقى ثنائي المحرك حتى شرط التقاعد.
- يُمنع تحويل E0.3.5 إلى حملة تنظيف: الـ134 unused-imports warning مؤجلة إلى E0.3.6.
- أي عمل جديد على المسارات المزدوجة يجب أن يستشهد بهذا التصنيف.
- معايير إغلاق E0.3.5: تصنيف 100% ✓، سلطة الإنتاج Arena ✓، ast_to_mir = verification only ✓، استيراد ميت مؤكد = 0 ✓، لا حذف legacy ✓، لا refactor سلوك ✓، هذا السجل ✓.

### مراجع ذات صلة

- ADR-001 (Arena Pipeline Migration)
- docs/compiler/ARENA_PARITY.md وARENA_PARITY_COMPLETE.md
- tests/e032_differential_parity.rs (بوابة corpus الفئوية)
