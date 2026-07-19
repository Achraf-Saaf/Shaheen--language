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
- **C4**: إزالة `resolve_type_from_identifier` — قيد التنفيذ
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

وظيفة `resolve_type_from_identifier` في `ast_to_mir.rs` كانت تعيد **حل النوع من النص** (string re-parsing)، مما يؤدي إلى:
- تكرار المنطق (duplicated logic)
- أخطاء مثل عدم دعم `&م` (mutable references)
- عدم التناسق مع التحليل الدلالي

### القرار (Decision)

**SemanticArena** هو المصدر الوحيد للحقيقة النوعية (Single Source of Truth).

- جميع الأنواع تُحل عبر `SemanticArena::type_of(node_id)`
- `resolve_type_from_identifier` ممنوع استخدامه في الميزات الجديدة
- الـ Arena pipeline لا يستخدم `resolve_type_from_identifier` أبدًا

### البدائل المرفوضة

| البديل | سبب الرفض |
|---------|-----------|
| ترك `resolve_type_from_identifier` | استمرار الأخطاء، مخالفة لقواعد الهندسة |
| توحيد ShahinType مع TypeKind | تكلفة عالية، أولويات أخرى |
| إزالة ShahinType فورًا | لا يمكن — المسار القديم يعتمد عليه |

### النتائج

- **إيجابي**: تم اكتشاف وإصلاح bug `&م` فورًا
- **إيجابي**: جميع الميزات الجديدة تبدأ بنظام أنواع موحد
- **سلبي**: `resolve_type_from_identifier` لا يزال موجودًا للمسار القديم (مع `#[deprecated]`)
- **سلبي**: دين تقني بقيمة P0 يحتاج C4 لإزالته

### سياسة Shahin Compiler Policy v1.1 — Rule 2

> جميع الأنواع يجب أن تأتي من `SemanticArena`، ولا يُعاد حل أي نوع من النص.
> أي كود جديد يستخدم `resolve_type_from_identifier` يُرفض في مراجعة PR.

**المراجع**: `src/semantic_arena.rs`, `src/ast_to_mir.rs:1059`, `src/type_context.rs`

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
