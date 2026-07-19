# Compiler Contract — دليل استخدام المواصفة

## ما هو Compiler Contract؟

هو **المواصفة الرسمية القابلة للتنفيذ** للمترجم شاهين.  
ليس مجرد توثيق — بل هو المصدر الذي يُشتق منه:

```
Compiler Contract (spec/contract.md)
        │
        ├── Verifier Rules ────────── src/mir_validator.rs
        ├── Pass Dependencies ────── src/pass_manager/ (deps, inv, preserves)
        ├── Conformance Tests ────── tests/spec/<stage>/
        ├── Documentation ────────── docs/ (auto-generated)
        └── IR Diff assertions ───── src/ir_diff.rs
```

## هيكل المجلدات

```
spec/
├── README.md              ← هذا الملف
├── contract.md            ← العقد الرسمي (مصدر الحقيقة)
├── invariants.md           ← الثوابت الشاملة لجميع الـ IRs
├── verifier_levels.md      ← تفاصيل مستويات التحقق الخمسة
└── passes/
    ├── canonicalize.md     ← عقد Pass: Canonicalize
    ├── constant-fold.md    ← عقد Pass: Constant Folding
    ├── dce.md              ← عقد Pass: Dead Code Elimination
    ├── copy-prop.md        ← عقد Pass: Copy Propagation
    ├── gvn.md              ← عقد Pass: Global Value Numbering
    ├── licm.md             ← عقد Pass: LICM
    ├── mir-validate.md     ← عقد Pass: MIR Verification
    └── mir-to-ir.md        ← عقد Pass: LLVM Codegen

tests/spec/
├── parser/
│   ├── valid/              ← يجب أن ينجح parsing
│   ├── invalid/            ← يجب أن يفشل parsing
│   ├── edge_cases/         ← حالات حدية
│   └── regression/         ← أخطاء سابقة (لا تتكرر)
├── semantic/
│   ├── valid/
│   ├── invalid/
│   ├── edge_cases/
│   └── regression/
├── ownership/
│   ├── valid/
│   ├── invalid/
│   ├── edge_cases/
│   └── regression/
├── mir/
│   ├── valid/
│   ├── invalid/
│   ├── edge_cases/
│   └── regression/
├── ssa/
│   ├── valid/
│   ├── invalid/
│   ├── edge_cases/
│   └── regression/
├── optimizer/
│   ├── valid/
│   ├── invalid/
│   ├── edge_cases/
│   └── regression/
└── backend/
    ├── valid/
    ├── invalid/
    ├── edge_cases/
    └── regression/
```

## كيفية القراءة

كل مرحلة في `contract.md` تحتوي على:

```
Stage: [name]
  Input:         ما تأخذه المرحلة
  Output:        ما تنتجه
  Requires:      ضمانات المراحل السابقة (تعتمد عليها)
  Guarantees:    ما تضمنه المرحلة (Post-conditions)
  Does NOT:      ما لا تضمنه صراحة
  Failure:       متى تفشل
  Complexity:    Time / Memory
  Invariants:    خصائص تبقى صحيحة دائماً
  Preserves:     ما لا تغيره المرحلة
  Invalidates:   ما تكسره المرحلة (يحتاج إعادة حساب)
  Verification:  أي Level يتحقق من هذه المرحلة
```

## كيفية التوسع

عند إضافة Pass جديد:

1. اكتب العقد في `spec/passes/<pass-name>.md`
2. حدد: `requires`, `preserves`, `invalidates`, `complexity`
3. أضف اختبارات في `tests/spec/<stage>/valid/`
4. الـ Pass Manager يقرأ العقد ليدير dependencies تلقائياً
