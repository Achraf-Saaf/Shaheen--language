# Compiler Invariants — الثوابت الشاملة

> هذا الملف هو **الدستور** (Constitution) لمترجم شاهين.
>
> هذه القواعد **لا تُكسر أبدًا** في أي Pull Request.
> أي كود ينتهك ثابتًا من هذه الثوابت يُرفض تلقائيًا في المراجعة.
>
> آخر تحديث: 2026-07-17

---

## كيف تقرأ هذا الملف

كل ثابت له:
- **رقم**: `I-NNN` للإشارة السريعة
- **الوصف**: شرح الثابت
- **النطاق**: أي مرحلة من المترجم يطبق عليها
- **العقوبة**: ماذا يحدث عند الكسر
- **المرجع**: رابط للكود أو ADR

---

## القسم 1: AST Invariants

### I-001: Every AST node has a span

كل عقدة AST تحمل `SourceSpan` يشير إلى موقعها في المصدر.

- **النطاق**: جميع مراحل AST (old + arena)
- **لماذا**: بدون span، التشخيصات لا تستطيع عرض موقع الخطأ
- **عقوبة الكسر**: تحذير في مراجعة PR، مطلوب إضافة span
- **حالة التطبيق**: ✅ مطبق في Lexer/Parser، ❌ بعض العقد في Phase 3 pending

### I-002: Arena owns NodeIds

Arena هو المالك الوحيد لـ `NodeId`. لا يوجد كود خارج `ast_arena.rs` ينشئ `NodeId`.

- **النطاق**: Arena pipeline (`src/ast_arena.rs`)
- **لماذا**: ضمان استقرار المعرفات وعدم التضارب
- **عقوبة الكسر**: رفض PR
- **المرجع**: `ADR-001`

### I-003: `block.terminator` exists

كل Basic Block في MIR له terminator واحد بالضبط في نهايته.

- **النطاق**: MIR (`src/mir.rs`)
- **لماذا**: شرط أساسي لصحة تحليل التدفق (CFG)
- **عقوبة الكسر**: فشل اختبارات الـ MIR validator
- **المرجع**: `spec/invariants.md`

### I-004: `block.id == index in blocks`

معرفات الـ Blocks متجاورة (0..n-1) وتطابق فهرسها في `Vec<BasicBlock>`.

- **النطاق**: MIR بعد canonicalization
- **لماذا**: الكفاءة — الوصول المباشر عبر index بدلاً من البحث
- **عقوبة الكسر**: فشل اختبارات الـ MIR validator

---

## القسم 2: Type System Invariants

### I-010: SemanticArena is the Single Source of Truth for types

جميع الأنواع تُحل عبر `SemanticArena::type_of(node_id)` فقط.

- **النطاق**: Arena pipeline
- **لماذا**: منع تكرار المنطق والأخطاء (مثل bug `&م`)
- **عقوبة الكسر**: رفض PR (Shahin Compiler Policy v1.1, Rule 2)
- **المرجع**: `ADR-002`, `src/semantic_arena.rs`

### I-011: MIR never guesses types

توليد MIR لا يخمن الأنواع أبدًا — كل نوع يأتي من التحليل الدلالي.

- **النطاق**: `ast_to_mir.rs` و `arena_to_mir.rs`
- **لماذا**: تخمين النوع = حذف معلومات = أخطاء وقت التشغيل
- **عقوبة الكسر**: رفض PR، مطلوب اختبار golden
- **المرجع**: `src/ast_to_mir.rs:1059` (دالة `resolve_type_from_identifier` — `#[deprecated]`)

### I-012: LLVM lowering never reparses source text

توليد LLVM IR لا يعيد تحليل النص المصدر أبدًا — كل المعلومات تأتي من MIR + semantic analysis.

- **النطاق**: `mir_to_ir.rs`
- **لماذا**: إعادة تحليل النص = تكرار مع وجود أخطاء محتملة
- **عقوبة الكسر**: تحذير، مطلوب إعادة هيكلة
- **المرجع**: `ADR-006`, `src/mir_to_ir.rs`

---

## القسم 3: Ownership & Borrow Invariants

### I-020: FunctionOwnershipSignature is the only ownership decision source

لا مسارات احتياطية (fallback paths) في نظام الملكية.

- **النطاق**: `ownership.rs`
- **لماذا**: predictability + testability
- **عقوبة الكسر**: فشل اختبارات التوقيع
- **المرجع**: `ADR-003`, `src/ownership.rs`

### I-021: No use-after-move

المتغير المنقول لا يُستخدم بعد النقل.

- **النطاق**: جميع مراحل الملكية
- **لماذا**: سلامة الذاكرة
- **عقوبة الكسر**: خطأ مترجم (compile error)
- **المرجع**: `spec/invariants.md`

### I-022: No double-free

كل Local يُحرر مرة واحدة فقط.

- **النطاق**: `drop_elaboration.rs`
- **لماذا**: سلامة الذاكرة
- **عقوبة الكسر**: خطأ مترجم أو undefined behavior

### I-023: Borrow lifetime ≤ owner lifetime

الاقتراض لا يعيش أكثر من المالك.

- **النطاق**: `borrow_check.rs`, `nll.rs`, `polonius.rs`
- **لماذا**: منع references المعلقة (dangling references)
- **عقوبة الكسر**: خطأ مترجم (borrow checker)
- **المرجع**: `ADR-011`

---

## القسم 4: Test & Quality Invariants

### I-030: Every compiler bug requires a regression test

كل خطأ في المترجم يجب أن يكون مصحوبًا باختبار regression.

- **النطاق**: جميع مراحل التطوير
- **لماذا**: منع عودة الأخطاء (regression prevention)
- **عقوبة الكسر**: رفض PR (Shahin Compiler Policy v1.1, Rule 4)
- **الأنواع المقبولة**: اختبار وحدة, اختبار تكامل, اختبار golden, اختبار lang_validation

### I-031: Every Arena feature requires 4 tests

كل ميزة جديدة في Arena pipeline تحتاج (Shahin Compiler Policy v1.1, Rule 6):

1. ✅ اختبار وحدة (Unit Test)
2. ✅ اختبار انحدار (Regression Test)
3. ✅ Golden MIR
4. ✅ Golden LLVM

- **النطاق**: Arena pipeline
- **عقوبة الكسر**: رفض PR

### I-032: No fix without Root Cause Analysis

أي إصلاح (fix) لا يُقبل بدون توثيق Root Cause Analysis (Shahin Compiler Policy v1.1, Rule 7):

- لماذا حدث الخطأ؟
- أين حدث؟
- لماذا لم يتم اكتشافه؟
- لماذا هذا الإصلاح دائم (permanent)؟

- **النطاق**: جميع إصلاحات الأخطاء
- **عقوبة الكسر**: رفض PR

---

## القسم 5: Code Quality Invariants

### I-040: Diagnostics never calculate line/column directly

التشخيصات لا تحسب line:column بنفسها — تستخدم `SourceManager.display(span)`.

- **النطاق**: جميع التشخيصات
- **لماذا**: الدقة + الأداء + التوحيد
- **عقوبة الكسر**: تحذير في مراجعة PR
- **المرجع**: `ADR-004`, `src/source_manager.rs`, `src/diagnostic_renderer.rs`

### I-041: No new features in old pipeline (`ast_to_mir.rs`)

لا تضاف ميزات جديدة في `ast_to_mir.rs` إلا إصلاحات حرجة (critical correctness fixes).

- **النطاق**: `ast_to_mir.rs`, `generate_mir_from_program`
- **لماذا**: الترحيل من المسار القديم إلى Arena
- **عقوبة الكسر**: رفض PR (Shahin Compiler Policy v1.1, Rule 1)
- **المرجع**: `ADR-001`, `ADR-008`

### I-042: All duplicate logic recorded in TECHNICAL_DEBT.md

أي منطق مكرر (duplicate logic) أو جسر توافق (compatibility layer) يُوثق فورًا في `TECHNICAL_DEBT.md`.

- **النطاق**: جميع مراحل الكود
- **لماذا**: الشفافية + التخطيط للإزالة
- **عقوبة الكسر**: تحذير في مراجعة PR (Shahin Compiler Policy v1.1, Rule 8)

---

## الملحق: تاريخ الثوابت

| الثابت | التاريخ | الحالة |
|--------|---------|--------|
| I-001 | 2026-06 | ✅ نافذ |
| I-002 | 2026-06 | ✅ نافذ |
| I-003 | 2026-06 | ✅ نافذ |
| I-004 | 2026-06 | ✅ نافذ |
| I-010 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-011 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-012 | 2026-07 | ✅ نافذ (جديد) |
| I-020 | 2026-06 | ✅ نافذ |
| I-021 | 2026-06 | ✅ نافذ |
| I-022 | 2026-06 | ✅ نافذ |
| I-023 | 2026-06 | ✅ نافذ |
| I-030 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-031 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-032 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-040 | 2026-06 | ✅ نافذ |
| I-041 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
| I-042 | 2026-07 | ✅ نافذ (جديد مع Shahin Policy v1.1) |
