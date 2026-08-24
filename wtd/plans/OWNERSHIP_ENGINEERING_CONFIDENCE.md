# 🦅 خطة الثقة الهندسية لنموذج الملكية (Ownership Engineering Confidence Plan)

> **الهدف النهائي:** جعل شاهين مترجمًا يتمتع بدرجة عالية من الثقة الهندسية في نظام الملكية
> — من خلال الفَزّ الواسع، والاختبار التفاضلي، والمشاريع الحقيقية، والضغط طويل الأمد، وتجميد المواصفة.

> **مبدأ حاكم:** أي ثغرة في نظام الملكية = فشل في الشهادة. لا انحراف عن العقد المجمّد.

---

## ✅ الأولويات الخمس (معتمد من المستخدم)

| # | الأولوية | الوحدة | الحالة |
|---|----------|--------|--------|
| 1 | Fuzzing واسع النطاق (عشرات الملايين عبر كل المراحل) | `fuzz/` + `tests/quality_million_fuzz.rs` | ⚪ |
| 2 | Differential testing ضد مرجع/مواصفة مستقرة لكل مرحلة | `tests/differential_tests.rs` + `golden/` | ⚪ |
| 3 | آلاف المشاريع الحقيقية | `projects/` + runner | ⚪ |
| 4 | Stress طويلة المدى مع مراقبة ذاكرة | `stress/` + `certs/performance_baseline.json` | ⚪ |
| 5 | تجميد نموذج الملكية (Ownership Specification Freeze) | `spec/04_ownership.md` v1.0 | ⚪ |

---

## 📋 خريطة التنفيذ (مرحلة بمرحلة)

### المرحلة 0 — تسليح الرئيسي ونظافة شجرة العمل
- [ ] مراجعة `git status` / `git diff --stat` وتصنيف التغييرات (توثيق/كود/انحدار)
- [ ] الالتزام الذري المنطقي قبل أي تجميد
- [ ] تحديث `STABILIZATION_MASTER_PLAN.md` + `STABILIZATION_ROADMAP.md` بمؤشرات رقمية

### المرحلة 1 — الفَزّ الواسع (10M+ عبر كل المراحل)
- [ ] توسيع `src/fuzzer.rs`: Generics, Traits, & / &mut حقيقية, Closures, nested structs/arrays, Enum+Match, Import/Extern
- [ ] إضافة **فَزّ LLVM IR** (ir_validator)
- [ ] إضافة **فَزّ Runtime** (تنفيذ + timeout)
- [ ] رفع العدد من 1M إلى **10M+** مع تصنيف انهيارات لكل مرحلة
- [ ] `fuzz/reports/` مع `crashes/` و `panic_corpus/` و `invalid_ir_corpus/` و `hang_corpus/`

### المرحلة 2 — Differential Testing لكل مرحلة
- [ ] مستوى Lexer: تحويل `differential_lexer.rs` إلى انحدار مع ذهبيات (`golden/lexer/`)
- [ ] مستوى Parser/AST: ذهبيات `golden/ast/`
- [ ] مستوى Semantic: ذهبيات للأخطاء الدلالية
- [ ] مستوى MIR: مقارنة مسارَي legacy/arena عبر `canonicalize` + `ir_diff`
- [ ] مستوى LLVM IR: مقارنة IR لبرامج متكافئة
- [ ] مستوى Runtime: مقارنة ناتج التنفيذ لمرجع مستقر
- [ ] توسيع `tests/differential_tests.rs`

### المرحلة 3 — آلاف المشاريع الحقيقية
- [ ] بناء مكتبة `projects/` (JSON, Markdown, SQL, Regex, HTTP, PNG, ZIP, Chess, VM...)
- [ ] runner يفحص: يترجم، MIR/IR صالح، ناتج مطابق لـ `expected.txt`
- [ ] `STRESS_FINDINGS.md` لكل اكتشاف
- [ ] معيار: 5+ مشاريع مبدئيًا ثم التوسع للآلاف

### المرحلة 4 — Stress طويلة المدى مع مراقبة ذاكرة
- [ ] حصاد `certs/performance_baseline.json` إلى معايير قابلة للتتبع
- [ ] حلقة stress تقيس: زمن البناء، ذاكرة المترجم (RSS/Heap)، الثبات لساعات/أيام
- [ ] تشغيل متكرر للحزم الذهبية + الفَزّ على المدى البعيد وكشف تسرب/انحدار
- [ ] `LONGTERM_LOG.md` + KPI شهري

### المرحلة 5 — تجميد نموذج الملكية (Ownership Specification Freeze)
- [ ] رفع `spec/04_ownership.md` إلى **عقد رسمي مفصّل v1.0**
- [ ] توثيق إجراءات التغيير (ADR / RFC / موافقة) وفق `FREEZE_POLICY.md`
- [ ] **حارس الملكية** يمنع أي انحراف عن العقد (من `tests/ownership/` و `stress_ownership/`)
- [ ] ربط الشهادة `certs/`: أي ثغرة ملكية → فشل الشهادة

---

## 📊 مؤشرات النجاح النهائية

| المؤشر | الهدف |
|--------|-------|
| Fuzzing | 10M+ برنامج: 0 Crash / 0 Panic / 0 Hang / 0 Invalid IR |
| Differential | 0 اختلاف عبر كل مرحلة للمرجع المستقر |
| المشاريع الحقيقية | آلاف المشاريع تُبنى دون أخطاء مترجم جديدة |
| Stress طويلة | لا انحدار أداء/ذاكرة على مدار ساعات-أيام |
| الملكية | مواصفة مجمّدة v1.0 + حارس + 0 ثغرات في الشهادة |
| الشهادة | `certs/` خضراء مع قيد الملكية إلزامي |

---

*"المترجم الممل هو المترجم الموثوق. الملكية المجمّدة هي العقد الذي لا يُكسر."*

