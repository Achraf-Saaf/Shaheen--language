# Technical Debt Register — سجل الديون التقنية

> هذا الملف هو المرجع الرسمي لجميع الديون التقنية في مترجم شاهين.
> كل دين له **معرف فريد**، **أولوية**، و **خطة إزالة**.
>
> الهدف: لا دين تقني بدون خطة. لا خطة بدون موعد.
>
> آخر تحديث: 2026-07-17

---

## كيفية إضافة دين جديد

1. اختر المعرف التالي (TD-NNN)
2. املأ القالب
3. أضفه إلى القسم المناسب حسب الأولوية

---

## القسم 1: الديون الحرجة (P0)

### TD-001: `legacy_type_adapter`

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Legacy Type Adapter — AST→MIR pipeline only |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 — حرج |
| **تاريخ الإدخال** | 2026-06 |
| **تاريخ الاكتشاف** | 2026-07-16 (أثناء Pointer Type Audit) |
| **السبب** | `legacy_type_adapter` في `ast_to_mir.rs` تحل الأنواع من النص للمسار القديم. ستُحذف مع إزالة `ast_to_mir`. |
| **الأثر** | غير مؤثر على المسار الجديد (Arena). مؤقت حتى تقاعد ast_to_mir. |
| **يعيق** | لا يعيق — adapter معزول في ast_to_mir فقط |
| **خطة الإزالة** | تُحذف تلقائيًا مع إزالة `ast_to_mir` في Sprint Gamma (Tier C) |
| **الحالة** | 🔄 في المعالجة (Phase 2: `#[deprecated]` + توثيق) |
| **المرجع** | `src/ast_to_mir.rs:1059`, `ADR-002` |

### TD-002: Old Pipeline (`ast_to_mir.rs` + `generate_mir_from_program`)

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Legacy compilation pipeline |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 — حرج |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | المسار القديم مبني على `Box<dyn Node>` ولا يدعم `NodeId` أو الـ semantic arena. صيانته تعيق التطوير. |
| **الأثر** | ميزات جديدة تحتاج تنفيذ مزدوج (old + arena)، bugs بسبب اختلاف المسارين |
| **يعيق** | جميع الميزات الجديدة التي لا تنوي دعم المسار القديم |
| **خطة الإزالة** | صيانة فقط (Maintenance Mode). C5: إزالة كاملة بعد اكتمال Arena pipeline |
| **الحالة** | ❌ في الصيانة فقط — لا ميزات جديدة (Shahin Policy v1.1, Rule 1) |
| **المرجع** | `ADR-001`, `ADR-008`, `src/ast_to_mir.rs` |

### TD-003: Legacy Type Resolver (old `ShahinType` system)

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Three type systems (ShahinType + TypeKind + TypeContext) |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 — حرج |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | وجود 3 تمثيلات مختلفة للأنواع (24-variant ShahinType, SemanticArena TypeKind, MIR TypeContext). كل منها يعيد تعريف الأنواع بشكل مختلف. |
| **الأثر** | أخطاء تحويل بين الأنظمة، صعوبة إضافة أنواع جديدة |
| **يعيق** | توحيد الأنظمة النوعية |
| **خطة الإزالة** | توحيد تحت SemanticArena. إزالة ShahinType بعد C5 |
| **الحالة** | 🔄 قيد التخطيط |
| **المرجع** | `src/semantic.rs`, `src/semantic_arena.rs`, `src/type_context.rs` |

### TD-004: Resolution Type Annotation (ArenaToMir wrapper) ✅ مُغلق

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Temporary compatibility layers in ArenaToMir |
| **المالك** | فريق المترجم |
| **الأولوية** | P0 — حرج |
| **تاريخ الإدخال** | 2026-07 |
| **تاريخ الإغلاق** | 2026-07-17 |
| **السبب** | `ArenaToMir::resolve_type_from_annotation`, `resolve_field_type_annotation`, `infer_expr_type`, `infer_struct_name_from_node` كانت جسور توافق مؤقتة لربط Arena types بـ ShahinType القديم. |
| **الأثر** | صيانة إضافية، إبطاء في الـ Arena pipeline |
| **الحل** | تم استبدال جميع call sites بـ `semantic.type_of()` مباشرة. تم حذف الدوال الأربعة. |
| **الحالة** | ✅ مغلق — تم في C4 |
| **المرجع** | `src/arena_to_mir.rs`, `ADR-002` |

---

## القسم 2: الديون العالية (P1)

### TD-010: Old Dereference Assignment

| الحقل | القيمة |
|--------|--------|
| **العنوان** | `*س = 10` not implemented in old pipeline |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 — عالي |
| **تاريخ الإدخال** | 2026-07-16 |
| **السبب** | `lower_infix_expression` في `ast_to_mir.rs:4718-4737` يبحث عن `DereferenceExpression` لكن parser ينتج `PrefixExpression("*")`. المسار القديم لا يعالج التعيين عبر الإشارة. |
| **الأثر** | `*var = value` يصبح no-op (قيمة 0). Golden test `mut_ref_param` يوثق هذا السلوك الخاطئ. |
| **يعيق** | استخدام mutable references في المسار القديم |
| **خطة الإزالة** | لن يُصلح في المسار القديم (Policy v1.1, Rule 1). المتوقع: Arena pipeline يعالجه بشكل صحيح في `arena_to_mir.rs:1625` |
| **الحالة** | ❌ لن يُصلح — Arena pipeline هو الحل |
| **المرجع** | `src/ast_to_mir.rs:4718`, `ADR-008` |

### TD-011: Phase 3 Span Migration

| الحقل | القيمة |
|--------|--------|
| **العنوان** | AST nodes missing SourceSpan |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 — عالي |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | مع Phase 3، يجب أن تحمل جميع عقد AST `SourceSpan`. حاليًا بعض العقد لا تحمله. |
| **الأثر** | تشخيصات أخطاء بدون موقع دقيق في بعض الحالات |
| **خطة الإزالة** | Phase 3 من خطة الترحيل — Span Migration |
| **الحالة** | 🔄 مخطط (Phase 3) |
| **المرجع** | `docs/compiler_architecture.md` |

### TD-012: Dual Pipeline Test Duplication

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Tests duplicated between old and arena pipelines |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 — عالي |
| **تاريخ الإدخال** | 2026-07 |
| **السبب** | وجود مسارين يعني أن بعض الاختبارات تحتاج تنفيذ لكل مسار. |
| **الأثر** | وقت اختبار أطول، صيانة مزدوجة |
| **خطة الإزالة** | بعد C5 — إزالة اختبارات المسار القديم |
| **الحالة** | ❌ مؤقت |
| **المرجع** | `ADR-008` |

---

## القسم 3: الديون المتوسطة (P2)

### TD-020: Text-based LLVM IR Generation

| الحقل | القيمة |
|--------|--------|
| **العنوان** | String-based LLVM generation instead of IR Builder |
| **المالك** | فريق المترجم |
| **الأولوية** | P2 — متوسط |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | `mir_to_ir.rs` يولد نص LLVM IR كـ String بدلاً من استخدام LLVM IR Builder API |
| **الأثر** | أداء أقل، مخاطر أخطاء إملائية في التوليد |
| **خطة الإزالة** | بعد v0.7 (Stabilization)، الانتقال إلى LLVM IR Builder عبر qamar |
| **الحالة** | 🔄 قيد الاستخدام — مقبول مؤقتًا بفضل `ADR-006` |
| **المرجع** | `ADR-006`, `src/mir_to_ir.rs` |

### TD-021: Lexer Identifier Normalization

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Identifier normalization may hide real differences |
| **المالك** | فريق المترجم |
| **الأولوية** | P2 — متوسط |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | الـ Lexer يطبع الحروف (normalize): أ/إ/آ → ا, ة → ه, ى → ي. هذا يخفي اختلافات حقيقية بين الكلمات. |
| **الأثر** | بعض الكلمات المختلفة تصبح متطابقة بعد normalization |
| **خطة الإزالة** | بعد v0.8 — توثيق السلوك مع خيار disable normalization |
| **الحالة** | ❌ مقبول حاليًا |
| **المرجع** | `src/lexer.rs` |

### TD-022: qamar LLVM Binding Limitations

| الحقل | القيمة |
|--------|--------|
| **العنوان** | qamar lacks advanced LLVM features |
| **المالك** | فريق qamar |
| **الأولوية** | P2 — متوسط |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | qamar (ربط LLVM 18 المخصص) لا يدعم debug info, optimization passes المتقدمة |
| **الأثر** | debug experience ضعيف، optimization محدود |
| **خطة الإزالة** | توسيع qamar تدريجيًا لدعم LLVM API الكامل |
| **الحالة** | 🔄 قيد التطوير |
| **المرجع** | `src/qamar/` |

---

## القسم 4: الديون المنخفضة (P3)

### TD-030: Self-hosted Parser Test Failure

| الحقل | القيمة |
|--------|--------|
| **العنوان** | `test_self_host_trace` fails with 93 parser errors |
| **المالك** | فريق المترجم |
| **الأولوية** | P3 — منخفض |
| **تاريخ الإدخال** | 2026-06 |
| **السبب** | اختبار `parser::tests::test_self_host_trace` يحاول تحليل `combined_self_host.sha` (كود المترجم المكتوب بشاهين) ويتوقع 0 أخطاء parser لكن يحصل على 93 خطأ. |
| **الأثر** | فشل اختبار واحد في test suite |
| **خطة الإزالة** | تحسين دعم parser للـ self-hosted code |
| **الحالة** | ❌ معطل |
| **المرجع** | `src/parser.rs:2627` |

### TD-031: Benchmark Suite Missing

| الحقل | القيمة |
|--------|--------|
| **العنوان** | No compiler performance benchmarking |
| **المالك** | فريق المترجم |
| **الأولوية** | P3 — منخفض |
| **تاريخ الإدخال** | 2026-07 |
| **السبب** | لا يوجد suite لقياس أداء المترجم |
| **الأثر** | لا يمكن قياس أثر التغييرات على الأداء |
| **خطة الإزالة** | بعد v0.7 — إضافة معايير أداء |
| **الحالة** | 🔄 مخطط |
| **المرجع** | — |

---

### TD-032: Legacy Fallback Layer in SemanticAnalyzer Helpers

| الحقل | القيمة |
|--------|--------|
| **العنوان** | `if arena.exists { arena.write() } else { self.field.write() }` branch in every helper |
| **المالك** | فريق المترجم |
| **الأولوية** | P1 — عالي |
| **تاريخ الإدخال** | 2026-07-19 |
| **السبب** | كل Helper في `SemanticAnalyzer` (مثل `add_struct`, `get_struct`) يحتوي `if self.arena_for_analysis.is_some() { arena.register } else { self.field.insert }`. هذا الـ branching ضروري أثناء الترحيل لكنه ليس الشكل النهائي. |
| **الأثر** | 5 دوال (add/get/has/for_each) تحتوي على branching لكل نوع. سيزداد العدد مع إضافة الأنواع (enum, trait, alias). الكود النهائي يجب أن لا يحتوي على `if` — فقط `arena.register()`. |
| **خطة الإزالة** | تُحذف تلقائيًا عند إزالة المسار القديم (C5). في النهاية تصبح `add_struct()` مجرد `arena.register_struct()`. |
| **الحالة** | ❌ نشط — مؤقت حتى C5 |
| **المرجع** | `src/semantic.rs` — `add_struct`, `get_struct`, `has_struct`, `for_each_struct` + جميع helpers المستقبلية |

---

### TD-033: Inline Candidate Helpers

| الحقل | القيمة |
|--------|--------|
| **العنوان** | Trivial SemanticAnalyzer helpers that add no logic beyond Arena delegation |
| **المالك** | فريق المترجم |
| **الأولوية** | P2 — متوسط |
| **تاريخ الإدخال** | 2026-07-19 |
| **السبب** | بعد C5 (إزالة المسار القديم)، helpers مثل `add_struct()`, `get_struct()` ستصبح مجرد `arena.register_struct()` / `arena.lookup_struct()` بدون أي branching إضافي. هذه الـ helpers لن تكون ضرورية ويمكن استبدالها باستدعاء مباشر لـ Arena API. |
| **الأثر** | طبقة إضافية من التوجيه (indirection) مع ازدياد عدد helpers مع كل نوع جديد (حاليًا ~15 helper). ستصبح عبئًا صيانويًا بعد إزالة المسار القديم. |
| **خطة الإزالة** | بعد C5 — مراجعة كل helper وتحديد ما إذا كان يضيف أي logic إضافي. إذا كان مجرد `arena.lookup(...)`، يُحذف ويُستبدل باستدعاء مباشر للـ Arena API من المستهلك. |
| **الحالة** | ❌ نشط — مؤقت حتى C5 |
| **المرجع** | `src/semantic.rs` — جميع helpers ذات نمط TD-032 |

---

## الملحق: قالب إدخال دين جديد

```markdown
### TD-NNN: [العنوان]

| الحقل | القيمة |
|--------|--------|
| **الأولوية** | P0-P3 |
| **تاريخ الإدخال** | YYYY-MM |
| **السبب** | [شرح] |
| **الأثر** | [التأثير] |
| **خطة الإزالة** | [كيف ومتى] |
| **الحالة** | ❌ نشط / 🔄 قيد المعالجة |
```
