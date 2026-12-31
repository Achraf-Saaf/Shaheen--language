# Engineering Roadmap — خريطة الطريق الهندسية

> **⚠️ Reset (2026-08-15):** ترتيب الدورات الحالي في هذه الوثيقة **مرجع تاريخي**.
> القرارات الإدارية الجديدة (فريقان متوازيان، DX ladder، تجميد الـ Ownership، لا R9)
> في `docs/compiler/decisions/ROADMAP_RESET_2026-08-15.md` — **يُقرأ أولًا**.
>
> هذا الملف يوثق **الخطة الهندسية** للإصدارات القادمة من مترجم شاهين.
> ليست Roadmap تسويقية، بل **Engineering Roadmap**: الميزات، التحسينات، والديون التقنية المخطط لها لكل إصدار.
>
> **القاعدة**: لا إصدار بدون:
> - ✅ جميع اختبارات C1-C5 ناجحة
> - ✅ Golden LLVM tests محدثة
> - ✅ جميع الديون التقنية P0 مغلقة أو في المعالجة
> - ✅ Parity Gate: `parity-report` = Legacy 0 / Arena 0 / Gap 0
> - ✅ Certification: `certify --release` = Level 6+ (كل PR: `certify --fast`)
> - ✅ دورة حياة الميزة: راجع `docs/FEATURE_LIFECYCLE.md`
>
> آخر تحديث: 2026-08-15 (راجع `ROADMAP_RESET_2026-08-15.md`)

---

## تسلسل المراحل (Milestone Series)

> **الترقيم حسب ADR-020 (Roadmap Renumbering)** — راجع `ARCHITECTURE_DECISIONS.md`.

| المرحلة | المحتوى | الحالة |
|---------|---------|--------|
| I6 | Traits | ✅ مغلقة |
| I6.5 | Hardening (ProgressGuard, Monomorphization Audit, Unified Trait Diagnostics) | ✅ مغلقة |
| I7 | Const Generics — `Array<T, N>` والدعم الثابت | ✅ مغلقة |
| I8 | Generic Functions & Full Monomorphization | ✅ مغلقة |
| I9 | Specialization — Default Impl Override مع التخصص | ✅ مغلقة (I9.1, I9.2 منفّذة) |
| I10 | Dynamic Dispatch — trait objects و vtables | ✅ مغلقة (I10.2, I10.3, I10.4 منفّذة) |
| I11 | Modules / Packages | 📋 مخطط |
| I12 | Self-host Polishing / Beta | 📋 مخطط |

---

## الوضع الحالي (2026-08-07) — Stable Compiler

> تحقّقت مرحلة **المترجم المستقر**: لم يعد السؤال "هل يعمل المترجم؟" بل
> "كيف نضيف ميزات دون كسر الاستقرار؟". كل ميزة جديدة تمر بدورة حياة كاملة
> (`docs/FEATURE_LIFECYCLE.md`) تحمي الأصول التالية:

- ✅ **Parity = 0/0**: Legacy و Arena متكافئان على `combined_self_host.sha` (449 خطأ → 0)
- ✅ **Self-host** يترجم ويبني نفسه
- ✅ **Certification Level 6** (100/100) — وسم `v0.8.0-arena-parity` على HEAD
- ✅ **1154+ اختبار** في المكتبة، Golden، Fuzz، Stress، Ownership Guard، Bootstrap
- ✅ **CI Gate**: `.github/workflows/ci.yml` يفرض parity + certify على كل PR

---

## سياسة الإصدارات (Versioning Policy — ADR-021)

> أرقام الإصدارات تعبّر عن مراحل معمارية (راجع `ARCHITECTURE_DECISIONS.md` — ADR-021).

| الإصدار | المحتوى |
|---------|---------|
| v0.6.x | إصلاحات أخطاء فقط فوق حقبة v0.6.0 |
| v0.7.0 | اكتمال Specialization (I9) |
| v0.8.0 | Dynamic Dispatch / Object Safety (I10) |
| v1.0.0 | أول إصدار مستقر للاستخدام |

## تفصيل I9 (Specialization)

| الفرع | المحتوى | المرجع |
|-------|---------|--------|
| I9.1 | Default Impl Override — concrete wins per-method | ✅ منفّذ (880/880) |
| I9.2 | Candidate Ranking — بنية المرشحين وعدم كسر التعادل | ✅ **Phase A منفّذ (889/889)** — `docs/compiler/specialization-candidate-ranking.md` + ADR-022 |
| I9.3 | Generic Impl Support — impls عامة/بقيود (Rank 2/3/4) | ✅ **مكتمل (f189e11)** — دمج في master + وسم `v0.11-i9.3-generic-impl`؛ `cargo test --lib` 1170/1170 + Parity Gap 0 + `certify --fast` PASS |
| I9.4 | Diagnostic Polish — Ambiguous/Coherence | 🚧 **منفّذ (C1b)** — كود + اختبارات + بوابات خضراء، بانتظار commit/وسم | `docs/compiler/i9-4-diagnostic-polish-rfc.md` — `AmbiguousMethodCall`=11 / E20012، D5 (تكرار E20005)، D4 (عرض الأكواد في CLI) |

---

## الإصدارات القادمة

> ⚠️ المخطط الزمني أدناه مرجع تاريخي (2026-07-31). التسلسل الحالي المعتمد موجود في
> جدول **دورات الميزات القادمة** أعلاه.

```mermaid
gantt
    title Shahin Compiler Roadmap
    dateFormat  YYYY-MM
    axisFormat  %Y-%m
    
    section v0.5 (H2 2026)
    Arena Default          : 2026-07, 2026-09
    Typed MIR              : 2026-08, 2026-10
    Borrow Checker Polish  : 2026-08, 2026-09
    
    section v0.6 (H1 2027)
    Generics               : 2027-01, 2027-03
    Traits                 : 2027-02, 2027-04
    Pattern Matching       : 2027-03, 2027-05
    
    section v0.7 (H2 2027)
    Optimizer              : 2027-07, 2027-09
    Exception Handling     : 2027-08, 2027-10
    
    section v0.8 (H1 2028)
    LSP                    : 2028-01, 2028-03
    Package Manager        : 2028-02, 2028-04
    Module System          : 2028-03, 2028-05
    
    section v1.0 (H2 2028)
    Stable Language        : 2028-07, 2028-09
    Self-hosting Complete  : 2028-08, 2028-10
```

---

## v0.5 — Arena Default (هدف: نهاية 2026)

### الميزات الجديدة

| الميزة | الوصف | الأولوية |
|--------|-------|----------|
| **Arena Pipeline becomes Default** | المسار الجديد (Arena) يصبح default. المسار القديم يبقى متاحًا عبر flag لكنه لا يحصل على ميزات جديدة. | P0 |
| **Typed MIR** | MIR يحمل معلومات النوع (type information) لكل قيمة — ينهي اعتماد MIR على إعادة استعلام الـ Semantic. | P0 |
| **Borrow Checker Polish** | تحسين نظام الملكية: تغطية حالات edge, تحسين رسائل الأخطاء, دعم أنماط الاقتراض المعقدة. | P1 |

### الديون التقنية المستهدفة

| المعرف | الدين | الخطة |
|--------|------|-------|
| TD-001 | `legacy_type_adapter` | تُحذف مع ast_to_mir |
| TD-002 | Old Pipeline | **C5: إزالة كاملة** |
| TD-004 | ArenaToMir compatibility layers | إزالة مع المسار القديم |
| TD-011 | Phase 3 Span Migration | **إكمال: كل عقدة تحمل Span** |

### معايير النجاح

- ✅ جميع اختبارات 659+ ناجحة (باستثناء `test_self_host_trace`)
- ✅ 20+ Golden LLVM tests
- ✅ Old pipeline يمكن تشغيله عبر `--old-pipeline` flag فقط
- ✅ Cross-Pipeline Equivalence Suite مدمجة في CI

---

## v0.6 — Generics & Traits (هدف: منتصف 2027)

### الميزات الجديدة

| الميزة | الوصف | الأولوية |
|--------|-------|----------|
| **Generics (Full)** | Monomorphization كامل، generic constraints، type inference للـ generics. | P0 |
| **Traits (Full)** | تعريف traits، implement traits، dispatch (static + dynamic trait objects). | P0 |
| **Pattern Matching** | Destructuring، guards، range patterns، exhaustiveness checking. | P1 |
| **Closures (Full)** | Nested closures, closure return type inference, capturing by move/borrow. | P1 |

### الديون التقنية المستهدفة

| المعرف | الدين | الخطة |
|--------|------|-------|
| TD-003 | Three type systems | توحيد تحت SemanticArena |
| TD-012 | Dual Pipeline Test Duplication | إزالة اختبارات المسار القديم |

### معايير النجاح

- ✅ البرامج المكتوبة بـ generics تُترجم بشكل صحيح
- ✅ Traits مع static dispatch تعمل
- ✅ Pattern matching الشامل (exhaustive) يعمل
- ✅ جميع golden tests محدثة للـ generics و traits

---

## v0.7 — Optimizer & Robustness (هدف: نهاية 2027)

### الميزات الجديدة

| الميزة | الوصف | الأولوية |
|--------|-------|----------|
| **Optimizer Passes** | Constant folding (متقدم)، Dead Code Elimination، Inlining، Loop Invariant Code Motion. | P0 |
| **Exception Handling** | Try/Catch/Finally أو Result type مع `?` operator. | P1 |
| **Alias Analysis** | تحليل الـ aliases لتحسين جودة الكود المولد وتقليل الـ bounds checks. | P2 |
| **Memory SSA** | تحويل MIR إلى Memory SSA form لتحسين تحليل الذاكرة. | P2 |

### الديون التقنية المستهدفة

| المعرف | الدين | الخطة |
|--------|------|-------|
| TD-020 | Text-based LLVM IR | الانتقال إلى LLVM IR Builder |
| TD-031 | Benchmark Suite | إضافة معايير أداء للمترجم |

### معايير النجاح

- ✅ تحسين زمن التنفيذ (performance benchmarks تظهر تحسنًا)
- ✅ DCE + Inlining تعمل بشكل صحيح على برامج حقيقية
- ✅ التعامل مع الأخطاء لا ينهي البرنامج فجأة

---

## v0.8 — Developer Experience (هدف: منتصف 2028)

### الميزات الجديدة

| الميزة | الوصف | الأولوية |
|--------|-------|----------|
| **LSP (Full)** | Autocomplete, go-to-definition, find-all-references, diagnostics in real-time, hover info, code actions. | P0 |
| **Formatter** | Formatter آلي للكود (يشبه rustfmt أو prettier). | P1 |
| **Package Manager** | نظام إدارة الحزم (npm/cargo-like). | P1 |
| **Module System (Full)** | الاستيراد/التصدير الكامل، namespaces, re-export. | P1 |
| **Async/Await (Full)** | البرمجة غير المتزامنة المكتملة. | P1 |

### الديون التقنية المستهدفة

| المعرف | الدين | الخطة |
|--------|------|-------|
| TD-021 | Lexer Identifier Normalization | توثيق مع خيار تعطيل |
| TD-030 | Self-hosted Parser Test | إصلاح اختبار self-hosting |

### معايير النجاح

- ✅ LSP يعمل مع VS Code (أو أي محرر LSP)
- ✅ Formatter ينتج كودًا قابلاً للقراءة
- ✅ Package manager يمكنه تثبيت ونشر الحزم
- ✅ Self-hosting test ينجح (93 → 0 parser errors)

---

## v1.0 — Stable Language (هدف: نهاية 2028)

### الميزات الجديدة

| الميزة | الوصف | الأولوية |
|--------|-------|----------|
| **Stable Language** | Grammar 1.0 نهائي — لا تغييرات breaking بعد الإصدار. | P0 |
| **Incremental Compilation** | إعادة ترجمة الملفات المتغيرة فقط — تسريع الـ edit-compile loop. | P1 |
| **Backward Compatibility Policy** | سياسة توافق محدد: ما يتغير، وما يبقى ثابتًا بين الإصدارات. | P1 |

### الديون التقنية المستهدفة

| المعرف | الدين | الخطة |
|--------|------|-------|
| كل ما تبقى | جميع الديون P0-P3 | إغلاق أو تأجيل بشكل رسمي |

### معايير النجاح

- ✅ الإصدار 1.0 — أول إصدار مستقر
- ✅ التوثيق الكامل (جميع الملفات الخمسة مكتملة)
- ✅ لا أخطاء معروفة في bug tracker
- ✅ المترجم يبني نفسه (Self-hosting: Shahin written in Shahin)

---

## ملاحظات

1. **التواريخ تقديرية**: هذه التواريخ تعتمد على الموارد المتاحة. قد تتغير.
2. **الأولويات قابلة للتعديل**: إذا ظهرت حاجة ملحة (مثل bug أمني)، الأولوية تتغير.
3. **الجودة قبل السرعة**: لا إصدار بدون اختبارات كاملة.
4. **المسار القديم**: مع v0.5، المسار القديم يصبح opt-in. مع v0.6، يختفي تمامًا.

---

## دورات الميزات القادمة (Feature Cycles)

> تسلسل معتمد: ميزة واحدة في كل دورة، من أول سطر SPEC إلى شهادة إصدار،
> مع بقاء جميع البوابات حارسًا (Parity / Certification / Fuzz / Stress / Ownership / Self-host).
> الرابط: `docs/FEATURE_LIFECYCLE.md`.

| # | الدورة | الحالة | ملاحظات |
|---|--------|--------|---------|
| C1 | **Generics (إكمال I9.3)** | ✅ **مكتمل** — دمج في master (f189e11) + وسم `v0.11-i9.3-generic-impl` + شهادة fast PASS | Generic Impl Support (Rank 2/3/4) — parser + semantic_arena (قاعدة التكرار) + arena_to_mir (D6 partial order / Ranks 3-4 / has_impl حقيقي). I7/I8 (Const Generics + Generic Functions) مغلقة سابقًا |
| C1b | **I9.4 — Diagnostic Polish (Ambiguous/Coherence)** | ✅ **منفّذ — كود + اختبارات + بوابات خضراء (1177/1177، Parity Gap 0، certify Level 3)** — بانتظار commit/وسم | `docs/compiler/i9-4-diagnostic-polish-rfc.md` (RFC معتمد): `AmbiguousMethodCall`=11 → E20012 (رسالة D6 عربية تُسرد المرشحين والرتبة)، `TraitDiagnostic.best_rank/candidates` في كل المُنشئات، `ambiguous_call_diagnostic`/`rank_number`/`coded_trait_message`، D5 (E20005 في مساري التكرار العام/الملموس)، D4 (CLI يعرض `[E…]`). T3/T4/T7 على طبقة الإرسال الحقيقية بسبب فجوات E2E موجودة مسبقًا (G-TYPE-001 و`ت` في blanket مقيد) — موثقة في RFC §6 |
| C2 | **C2 — Const Evaluation (متقدم)** | ✅ **مُغلق رسميًا (Closed)** — Commit `b01d181` (12 ملفًا staged فقط) + وسم annotated `v0.13-c2-const-eval` + إعادة شهادة خضراء | `docs/compiler/c2-const-eval-rfc.md` (RFC + §11 حالة التنفيذ + سجل إغلاق): `ثابت` على مستوى البيان (D1)، ربط `evaluate()` بالأحجام/التمييزات/المُهيّئات (D2/D3/D4/D5)، E20013..E20017 (D6)، حتمية + بوابات (D7). القياس النهائي على الحالة الموسومة: 1211 passed / 0 failed / 7 ignored، self-host + fuzz 687s + stress + ownership + golden كلها خضراء، parity raw Legacy 0 / Arena 0 / Gap 0، certify --fast **Level 3** ثم certify --release **Level 6 Production Grade (100/100)** بعد الـ tag. انحرافات موثقة: كلمة التعداد الصحيحة `نوع` (لا `تعداد`)، T8 استُبدل فيه `دالة()` بنداء حقيقي لأن `دالة` كلمة مفتاحية، E20015 يُنمذج الآن بـ `ConstError::DivisionByZero` مستقلة، تمييزات implicit تتبع prev+1 (لا duplicate detection — T7 تتطلب [2,2]). لا push إلى origin (تاريخ منفصل — دورة مستقلة) |
| C3 | Optimizer (Passes متقدمة) | 📋 مخطط | Const folding / DCE / Inlining / LICM |
| C4 | Modules / Packages | 📋 مخطط | I11 — الاستيراد/التصدير الكامل |
| C5 | Package Manager | 📋 مخطط | npm/cargo-like |
| C6 | LSP (كامل) | 📋 مخطط | Autocomplete / go-to-def / diagnostics |
| C7 | Async/Await | 📋 مخطط | البرمجة غير المتزامنة |

**لماذا Generics أولًا؟** لأنها تختبر كامل البنية: نظام Traits، الملكية، استنتاج
الأنواع، Monomorphization، MIR، LLVM، وملف الـ self-host نفسه. نجاحها فوق هذا
الأساس هو أقوى دليل على صحة المعمارية.

---

## انظر أيضًا

- `ARCHITECTURE_DECISIONS.md`: لماذا اتخذنا هذه القرارات
- `TECHNICAL_DEBT.md`: ما الذي نصلحه قبل كل إصدار
- `COMPILER_INVARIANTS.md`: القواعد التي لا نكسرها
- `KNOWN_LIMITATIONS.md`: ما لم نبنِ بعد
- `docs/compiler/history/`: السجل الزمني للتطور
