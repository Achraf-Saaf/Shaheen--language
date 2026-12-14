# Compiler Architecture Documentation

> هذا المجلد يحتوي على التوثيق الرسمي لمعمارية مترجم شاهين.

> **رؤية المنتج الكاملة (المظلّة العليا):** [`SHAHIN — MASTER PRODUCT & ARCHITECTURE ROADMAP`](../SHAHIN-MASTER-PRODUCT-ARCHITECTURE-ROADMAP.md) — تربط الرؤية (Full-Stack، Native UI/AI، Web/Desktop/Mobile، التكامل العالمي) بالقرارات الهندسية المقاسة وتتبع المهام؛ ليست تصريح تنفيذ.

## الهيكل

```
docs/compiler/
├── decisions/
│   ├── ARCHITECTURE_DECISIONS.md  — سجل القرارات المعمارية (ADRs)
│   ├── COMPILER_INVARIANTS.md     — الثوابت الشاملة (لا تُكسر)
│   ├── TECHNICAL_DEBT.md          — سجل الديون التقنية
│   ├── KNOWN_LIMITATIONS.md       — الميزات غير المكتملة
│   └── ROADMAP.md                 — خريطة الطريق الهندسية
│
├── history/
│   ├── 2026-06.md                 — تاريخ شهر يونيو 2026
│   └── 2026-07.md                 — تاريخ شهر يوليو 2026
│
└── README.md                      — هذا الملف
```

## كيف تقرأ التوثيق

1. **جديد في المشروع؟** → ابدأ بـ `ARCHITECTURE_DECISIONS.md` لفهم لماذا
2. **تكتب Pull Request؟** → اقرأ `COMPILER_INVARIANTS.md` أولاً
3. **تخطط لميزة؟** → اقرأ `ROADMAP.md` + `TECHNICAL_DEBT.md`
4. **تبلغ عن خطأ؟** → اقرأ `KNOWN_LIMITATIONS.md` — قد يكون limitation معروفًا
5. **تريد فهم القرارات السابقة؟** → اقرأ `history/` — سجل زمني

## وثائق أخرى

- [Arena AST Spec](../architecture/ast.md) — مواصفات AST-1
- [Compiler Pipeline](../architecture/compiler_pipeline.md) — مواصفات الـ pipeline الكاملة
- [Semantic Analyzer](../architecture/semantic.md) — مواصفات التحليل الدلالي
- [Language Grammar](../../LANGUAGE_GRAMMAR.md) — قواعد اللغة
- [Compiler Invariants](../../spec/invariants.md) — الثوابت الفنية (technical invariants)
- [Execution Order](../../execution_order.md) — ترتيب تنفيذ MIR passes
