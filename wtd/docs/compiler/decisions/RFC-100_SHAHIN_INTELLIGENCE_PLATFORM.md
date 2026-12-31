# RFC-100 — Shahin Intelligence Platform (SIP)

**الحالة:** Deferred (Future Architecture Proposal)
**الأولوية:** بعد اكتمال Compiler Core
**التنفيذ:** بعد استقرار SemanticArena و MIR و Type System
**المسؤول:** قائد الفريق (مؤجل)

> هذه الوثيقة تمثل دستور نظام الذكاء في شاهين. ليست مجرد ملاحظات، بل إطار معماري كامل يُرجَع إليه عند بدء التنفيذ. لا يُنفَّذ أي جزء منها قبل اكتمال البنية الأساسية للمترجم.

---

## 1. Vision

لماذا نريد الذكاء داخل اللغة؟

ليس:
> "ندعم AI"

بل:
> اللغة نفسها تساعد الإنسان والذكاء الاصطناعي على إنتاج برامج صحيحة وآمنة ويمكن فهمها.

### المشاكل التي تعالجها هذه الرؤية

| المشكلة | في Rust | في C++ | في Python |
|---------|--------|--------|-----------|
| أدوات الذكاء خارجية | LSP + Copilot أدوات منفصلة | نفس الشيء | نفس الشيء |
| لا وعي للمترجم بسياق الـ AI | المترجم ينتج أخطاء والـ AI يحاول فهمها | — | — |
| الـ LSP يعطي معلومات لا يفهمها الـ AI | JSON tokens بدون سيمانتيك | — | — |
| Copilot يخترع كودًا بدون ضمانات | لا يمر على Borrow Checker | يخترع undefined behavior | يخترع أخطاء运行时 |

### لماذا لا تكفي الحلول الحالية؟

- **LSP**: يعطي معلومات عن النوع فقط، لا عن الـ Ownership، الـ Lifetimes، الـ Borrow Graph، إلخ.
- **Copilot**: نموذج لغوي خارجي لا يفهم دلالات اللغة. ينتج كودًا يبدو صحيحًا لكنه غالبًا مكسور.
- **GitHub Copilot Chat**: يعتمد على سياق ناقص (ملفات مفتوحة فقط)، ولا يستطيع سؤال المترجم عن التحليل الكامل.

### لماذا يجب أن يكون الذكاء داخل اللغة نفسها؟

لأن المترجم هو مصدر الحقيقة الوحيد. أي ذكاء خارجي سيظل يعاني من:
1. فجوة بين ما يراه وما يعرفه المترجم.
2. عدم القدرة على التحقق من صحة الاقتراحات.
3. تكلفة سياق عالية جدًا (إرسال ملفات كاملة).

---

## 2. Design Principles

> هذه أهم صفحة في الوثيقة. المبادئ التالية تمنع انحراف المشروع مستقبلًا.

1. **AI is not an external assistant.**  
   الذكاء جزء من بنية اللغة، ليس إضافة خارجية.

2. **AI is part of the language architecture.**  
   المترجم يبني Knowledge Graph، والـ AI يقرأ منه.

3. **Human remains in control.**  
   كل قرار أخير يعود للمبرمج. الذكاء يقترح فقط.

4. **AI never changes semantics.**  
   الذكاء لا يغير سلوك البرنامج. لا يضيف Side Effects.

5. **Every AI suggestion is deterministic.**  
   نفس المترجم + نفس الكود = نفس الاقتراح.

6. **AI can explain.**  
   ليس فقط "ماذا"، بل "لماذا".

7. **AI cannot silently rewrite code.**  
   كل تغيير يُعرض على المستخدم. لا Auto Commit.

8. **Compiler is the source of truth.**  
   الـ AI يستهلك معرفة المترجم، لا ينتج معرفة جديدة.

9. **AI consumes compiler knowledge.**  
   لا يقرأ ملفات المصدر مباشرة. يقرأ Semantic Graph.

10. **Every suggestion passes through the compiler.**  
    لا يمكن اقتراح كود لا يجتاز Type Checker.

---

## 3. Long-Term Goals

### Goal A: لغة أسهل للإنسان
- تقليل الأحرف المكررة.
- رسائل خطأ تفهمها البشر.
- توثيق تلقائي من الـ Semantic Graph.

### Goal B: لغة أسهل للـ AI
- AST موحد.
- Semantic Graph كامل.
- MIR قابل للقراءة.

### Goal C: أفضل لغة لتحليل المشاريع الضخمة
- Call Graph.
- Import Graph.
- Ownership Graph.
- Impact Analysis.

### Goal D: أفضل لغة للصيانة بعد عشر سنوات
- توثيق حي (Living Documentation).
- تحليل依赖性 للتحديثات.
- كشف Dead Code.

### Goal E: أفضل لغة للأنظمة الحرجة
- Reproducible Builds.
- Full Traceability.
- Safety Policies.

---

## 4. AI Architecture

```
Compiler
    │
Semantic Arena
    │
Knowledge Graph
    │
AI Interface
    │
LLM
```

**وليس:**

```
Editor
   │
LLM
```

الفارق جوهري: في التصميم المقترح، الـ LLM يستهلك معرفة منظمة من المترجم، لا نصوصًا عشوائية من المحرر.

### المكونات

| المكون | الوظيفة |
|--------|---------|
| Compiler | يحلل الكود وينتج Semantic Arena |
| Semantic Arena | المستودع المركزي لجميع المعرفة الدلالية |
| Knowledge Graph | يمثل العلاقات بين الكيانات (دوال، أنواع، متغيرات) |
| AI Interface | API موحد للاستعلام عن المعرفة |
| LLM | نموذج لغوي يستهلك الـ API لتوليد الاقتراحات |

---

## 5. Compiler Knowledge Graph

> ربما أهم فكرة في المشروع كله. الـ Knowledge Graph هو ما يفرق SIP عن أي أداة ذكاء اصطناعي أخرى.

### معلومات سيوفرها الـ Knowledge Graph

- **Functions** — التوقيع، الاستدعاءات، الـ CFG
- **Types** — التعريف، الحقول، العلاقات
- **Traits** — التعريف، التطبيقات، الـ Bounds
- **Ownership** — من يملك ماذا
- **Borrow Graph** — من يستعير ماذا
- **Lifetime Graph** — كم تعيش كل قيمة
- **Control Flow** — كيف يتدفق التنفيذ
- **Call Graph** — من يستدعي من
- **Import Graph** — من يستورد من
- **Modules** — تنظيم المشروع
- **Documentation** — التعليقات المرتبطة بالكيانات
- **Diagnostics** — الأخطاء والتحذيرات مع أماكنها
- **Contracts** — العقود (Pre/Post Conditions)
- **Generics** — المعاملات العامة مع التعويضات
- **Permissions** — الصلاحيات (للأنظمة الحرجة)
- **Memory Layout** — ترتيب الحقول في الذاكرة
- **Unsafe Regions** — أين يوجد كود غير آمن
- **Const Evaluation** — القيم الثابتة

أي شيء يعرفه الـ Compiler يجب أن يكون متاحًا للـ AI.

---

## 6. AI Query API

كيف يسأل الذكاء؟

**بدل** قراءة ملفات المشروع بنفسه، **يستعلم** من الـ Knowledge Graph.

| الاستعلام | الوصف |
|-----------|-------|
| `find_function(name)` | البحث عن دالة بالاسم |
| `explain_type(name)` | شرح نوع (تعريفه، حقوله، أين يستخدم) |
| `trace_lifetime(var)` | تتبع عمر متغير |
| `explain_ownership(var)` | شرح ملكية متغير |
| `why_error(diag)` | تفسير خطأ معين |
| `generate_fix(diag)` | اقتراح إصلاح لخطأ |
| `suggest_optimization(func)` | اقتراح تحسين لدالة |
| `show_memory_layout(type)` | عرض تخطيط الذاكرة لنوع |
| `impact_analysis(change)` | تحليل تأثير تغيير على المشروع |
| `dead_code()` | كشف الكود الميت |

---

## 7. AI Context Model

كيف يحصل الذكاء على السياق؟

**بدل** إرسال 300 ملف (مثل Copilot)، **يرسل فقط**:

1. Current Function (الدالة الحالية)
2. Current Module (الوحدة الحالية)
3. Dependencies (التبعيات المباشرة)
4. Used Types (الأنواع المستخدمة)
5. Nearby Symbols (الرموز القريبة)
6. Ownership Graph (العلاقات للمتغيرات المحلية)
7. Diagnostics (الأخطاء المتعلقة)

هذا يقلص حجم الـ Token بنسبة **تصل إلى 90%** مقارنة بإرسال ملفات كاملة.

---

## 8. AI Safety

قسم كامل للسلامة.

### القواعد الأساسية

1. **الذكاء لا يغير الكود تلقائيًا.**  
   كل تغيير يُعرض على المستخدم.

2. **كل Patch يظهر للمستخدم.**  
   لا يوجد Silent Edit.

3. **لا يوجد Auto Commit.**  
   المستخدم يقرر متى يcommit.

4. **كل اقتراح قابل للتراجع.**  
   Undo بخطوة واحدة.

5. **أي اقتراح يجب أن يمر على Compiler.**  
   لا يمكن اقتراح كود لا يجتاز التحليل.

6. **لا يوجد اقتراح يكسر Type System.**  
   الـ Compiler يتحقق قبل العرض.

### الضمانات

- الـ AI **لا يستطيع** تعديل الـ AST مباشرة.
- الـ AI **لا يستطيع** تعديل MIR.
- الـ AI **لا يستطيع** تجاوز الـ Borrow Checker.
- الـ AI **لا يستطيع** تجاوز Type System.
- الـ AI **لا يضيف** Imports بدون موافقة.
- الـ AI **لا يغير** Public API بدون موافقة.

---

## 9. Deterministic AI

> ميزة قوية جدًا تميز شاهين عن أي أداة أخرى.

المبدأ:

```
Compiler
    ↓
Truth
    ↓
AI
```

**وليس العكس.**

### أمثلة

| الموقف | Compiler | AI |
|--------|----------|-----|
| "missing lifetime" | خطأ محدد | لا يستطيع اختراع تفسير آخر |
| "type mismatch" | نوع متوقع ≠ نوع موجود | يشرح الفرق بناءً على تحليل المترجم فقط |
| "ownership error" | تحليل دقيق للملكية | يشرح سبب الخطأ كما يراه المترجم |

النتيجة: **نفس المترجم + نفس الكود = نفس الشرح.**

---

## 10. AI Training Format

كيف ندرب النماذج على شاهين؟

**بدل** Source Code (مثل النماذج الحالية)، يمكن التدريب على:

1. **AST** — الشكل المجرد للكود
2. **Semantic Graph** — العلاقات الدلالية
3. **MIR** — التمثيل الوسيط
4. **Diagnostics** — الأخطاء مع أسبابها
5. **Ownership** — تحليل الملكية
6. **Type Graph** — العلاقات بين الأنواع

هذا يعطي نتائج أفضل بكثير لأن النموذج لا يضطر إلى "اكتشاف" الدلالات بنفسه.

---

## 11. Enterprise Features

الشركات الكبيرة تحتاج:

| الميزة | الوصف |
|--------|-------|
| Architecture Analysis | تحليل معماري كامل للمشروع |
| Impact Analysis | تأثير أي تغيير على كل المشروع |
| Dependency Graph | رسم بياني للتبعيات |
| Dead Code | كشف الكود غير المستخدم |
| Security Review | مراجعة أمنية آلية |
| Performance Review | تحليل أداء |
| Refactoring Plans | خطط إعادة هيكلة |
| Migration Plans | خطط ترحيل (مثل C++ → Shahin) |
| Compatibility Reports | تقارير التوافق |
| AI Documentation | توثيق تلقائي ذكي |

---

## 12. Safety Critical Systems

> قسم منفصل، ليس "للجيش" بل لأنظمة السلامة الحرجة.

يشمل:
- **Full Traceability** — إمكانية التتبع الكامل من المتطلب إلى الكود.
- **Reproducible Builds** — بناءات قابلة لإعادة الإنتاج.
- **Static Analysis** — تحليل ثابت قوي.
- **Safety Policies** — سياسات تمنع الميزات غير الآمنة.
- **AI-Assisted Code Review** — مراجعة كود مدعومة بالـ AI مع اعتماد قرار الإنسان.
- **Audit Logs** — سجلات تدقيق كاملة.

هذا يجعل اللغة مناسبة ليس فقط للتطبيقات العسكرية، بل للطيران والطب والصناعة.

---

## 13. Plugin System

كيف يضيف الآخرون ذكاءً جديدًا؟

- **AI Plugins** — وحدات ذكاء إضافية (مثل: مدقق أمان مخصص).
- **Custom Queries** — استعلامات مخصصة على الـ Knowledge Graph.
- **Custom Rules** — قواعد تحليل مخصصة للشركات.
- **Custom Generators** — مولدات كود مخصصة.

الـ Plugin System يضمن أن SIP لا يصبح عنق زجاجة، بل منصة مفتوحة.

---

## 14. Future AI Language Features

> لا تُنفَّذ الآن. تُسجَّل للرجوع إليها لاحقًا.

| الميزة | الوصف |
|--------|-------|
| `@explain` | شرح أي تعبير أو دالة |
| `@prove` | إثبات خاصية على الكود |
| `@verify` | التحقق من عقد |
| `@optimize` | اقتراح تحسين |
| `@document` | توليد توثيق |
| `@test` | اقتراح اختبارات |

---

## 15. Research Ideas

أفكار تجريبية لم تستقر بعد. تُسجَّل حتى لا تضيع.

- **AI-Driven Type Inference** — استنتاج أنواع متقدم باستخدام الـ AI.
- **Natural Language to Shahin** — تحويل اللغة الطبيعية إلى كود شاهين.
- **Self-Healing Code** — كود يصلح نفسه ضمن حدود آمنة.
- **AI-Generated Tests** — اختبارات مولَّدة بالذكاء.
- **Semantic Search** — بحث دلالي في قاعدة الكود.
- **AI Pair Programmer** — مبرمج مشارك ذكي.

---

## 16. Non‑Goals

> مهم جدًا. يحدد ما لن يفعله SIP أبدًا.

- ❌ لن نسمح للذكاء بتغيير الـ AST مباشرة.
- ❌ لن يستطيع تعديل MIR.
- ❌ لن يستطيع تجاوز الـ Borrow Checker.
- ❌ لن يستطيع تجاوز Type System.
- ❌ لن يضيف Imports وحده.
- ❌ لن يغير Public API بدون موافقة.
- ❌ لن يكون مسؤولاً عن أمان البرنامج.
- ❌ لن يحل محل اختبارات الإنسان.
- ❌ لن يكون Black Box — كل قرار قابل للتفسير.

---

## 17. Roadmap

```
Phase 0: Compiler
  ↓ (stable)
Phase 1: Semantic Arena
  ↓ (stable)
Phase 2: Canonical Type System
  ↓ (stable)
Phase 3: Stable MIR
  ↓ (stable)
Phase 4: Knowledge Graph
  ↓ (internal API)
Phase 5: AI API
  ↓ (stable API)
Phase 6: Editor Integration
  ↓ (stable)
Phase 7: Enterprise AI
  ↓ (stable)
Phase 8: Self-Improving Tooling
```

كل مرحلة تعتمد على استقرار المرحلة التي قبلها. لا يمكن البدء في Phase 4 قبل اكتمال Phase 3.

---

## الخلاصة

RFC-100 ليست خطة تنفيذ. **إنها دستور.** 

عندما يحين وقت بناء نظام الذكاء في شاهين، هذه الوثيقة هي المرجع:
- المبادئ تمنع الانحراف.
- المعمارية تمنع الفوضى.
- Non‑Goals تمنع التوسع غير المنضبط.
- Roadmap يمنع القفز فوق الأساسيات.

> "الذكاء ليس إضافة للغة. الذكاء هو سبب وجود اللغة."
