# R3-B.5 — Full Regression Report (تقرير التحقق من عدم وجود انحدار)

> **مرحلة:** R3-B.5 — Full regression (RFC §5 R3-B.5)
> **التاريخ:** 2026-08-12
> **المرجع:** docs/compiler/r3-b-access-borrow-state-machine.md §5/§6
> **الحالة:** ✅ **مقبولة (Accepted)** — لا تعديل على نموذج الـ ownership
> **النتيجة:** **0 regressions جديدة** بعد إصلاح harness الـ NLL — 2 regressions عُثر عليها وأُصلحت جذريًا (real spans)، والباقي pre-existing مطابق لـ baseline.

---

## 1. المنهجية (Methodology)

B.5 أُجريت بمقارنة الـ **worktree الحالي** (مع تعديلات R3-B غير الملتزمة) ضد **HEAD النظيف**
(`169ae0d` — R2 closure) عبر `git worktree` منفصل (`A:\r3b_head_check`):

1. تشغيل كل حزمة ownership على الـ worktree الحالي.
2. تشغيل **نفس الحزم** على HEAD النظيف.
3. أي اختبار يختلف نتيجته بين الاثنين = **regression جديدة** (كان يمر → أصبح يفشل).
4. أي اختبار يفشل في الاثنين = **pre-existing** (خارج نطاق R3-B، موثّق بـ F-OWN / F-EX).

> ملاحظة: `ownership_r3b` لا يمكن بناؤه على HEAD (يستخدم API جديد من B.1–B.4 مثل
> `convert_program_with_resolver` / `Location`)، لذلك يُقارن بالـ gate المعلن في RFC §6.

---

## 2. النتائج النهائية (Final Results)

### 2.1 الـ gates الرئيسية (RFC §6 baseline + التحديث)

| الحزمة | النتيجة الحالية | مرجع RFC §6 | الحكم |
|--------|----------------|-------------|-------|
| `cargo test --test ownership_r3b` | **18 passed / 0 failed** (T15 مُعاد تفعيله في B.4) | 15+1 مؤجَّل → 18 | ✅ **مرجع** |
| `cargo test --lib ownership` | **118 passed / 0 failed** | 118/0 | ✅ |
| `cargo test --lib` (full) | **1225 passed / 0 failed / 7 ignored** | 1225 baseline | ✅ |
| `cargo check --lib` | **clean** | clean | ✅ |

### 2.2 الحزم الست الكاملة (B.5 scope)

| الحزمة | HEAD النظيف | worktree الحالي | الفرق | الحكم |
|--------|------------|-----------------|-------|-------|
| `ownership_r3b` | غير قابل للبناء (API جديد) | 18/18 | — | ✅ |
| `ownership` (`--lib`) | 118/118 | 118/118 | 0 | ✅ |
| `ownership_tests` | 8/8 | 8/8 | 0 | ✅ |
| `ownership_stress_tests` | 15/18 (3 فشل) | **15/18** (3 فشل) | **0** | ✅ (بعد إصلاح harness) |
| `ownership_memory_safety` | 26/28 (2 فشل) | 26/28 (2 فشل) | 0 | ✅ |
| `ownership_concurrency` | 26/28 (2 فشل) | 26/28 (2 فشل) | 0 | ✅ |

### 2.3 حزم مساندة (كشف أوسع)

| الحزمة | HEAD | worktree | الفرق | الحكم |
|--------|------|----------|-------|-------|
| `ownership_edge_cases` | 23/32 (9 فشل) | **23/32** (9 فشل) | **0** | ✅ (بعد إصلاح harness) |
| `ownership_type_safety` | 29/32 (3 فشل) | 29/32 (3 فشل) | 0 | ✅ |
| `ownership_borrow` | 5/5 | 5/5 | 0 | ✅ |
| `ownership_move` | 3/3 | 3/3 | 0 | ✅ |

---

## 3. التحليل: regressions الجديدة (2) — أُصلحت جذريًا

قبل الإصلاح، كشفت المقارنة **2 regressions جديدة** ناتجة عن تعديلات R3-B:

| # | الاختبار | HEAD | worktree (قبل الإصلاح) | الجذر |
|---|----------|------|------------------------|-------|
| 1 | `ownership_stress_tests::stress_nll_complex_scenarios` | ✅ pass | ❌ fail | dummy spans |
| 2 | `ownership_edge_cases::edge_lifetime_nll_basic` | ✅ pass | ❌ fail | dummy spans |

### الجذر (Root Cause) — ليس liveness algorithm

الاختباران اللذان فشلا كانا يستخدمان الـ harness القديم `run_ownership_pass`
(بدون `set_spans` / بدون `convert_program_with_resolver`). هذا الـ harness ينتج
**dummy locations `(0,0)`** لكل عقدة.

تحت liveness الجديد R3-B.4:

```
nll_end_for(borrow):
    end = max(last_use(borrowed), last_use(holder))
          restricted to uses STRICTLY AFTER borrow start (loc > start)
```

مع `(0,0)` لا يتحقق `loc > start` أبدًا → `end = None` → `is_borrow_live_at` ترجع
`true` دائمًا → أي كتابة بعد آخر استخدام تُرفض خطأً.

> هذا **نفس الجذر الذي كشفه B.4** (المستخدم: "الـ test harness كان يقتل صلاحية
> التجربة") — المشكلة ليست في `is_borrow_live_at` بل في مصدر الـ `Location`.

### الإصلاح (Fix) — مطابق لقرار B.4

أُضيف `run_ownership_pass_with_spans` إلى `ownership_stress_tests.rs` و
`ownership_edge_cases.rs` (نفس نمط `ownership_r3b::run_ownership_pass_with_spans`):

- `SourceManager` + `FileId` حقيقي
- `convert_program_with_resolver` → `SpanTable` بمواقع حقيقية
- `pass.set_spans(spans)` → الـ pass يمرر locations حقيقية للمحرك

الاختباران الفاشلان فقط حُوّلا إليه. **لا تعديل على نموذج الـ ownership ولا على
المحرك** — سطر واحد لكل ملف (استدعاء الـ harness) + harness مشترك.

### إثبات (Verification)

```
edge_lifetime_nll_basic        → PASS (بعد الإصلاح)
stress_nll_complex_scenarios   → PASS (بعد الإصلاح)
```

---

## 4. الـ pre-existing failures (خارج نطاق R3-B)

الأخطاء التالية **موجودة في HEAD قبل تعديلات R3-B** (متطابقة في الـ worktree) —
ليست regressions، ومُدارة في مسارات مستقلة:

### 4.1 `ownership_concurrency` — 2 فشل (F-OWN-001 / F-OWN-002)

| الاختبار | التصنيف | الأساس |
|----------|---------|--------|
| `concurrency_data_race_prevention_two_mutable` | **F-OWN-001** (parser `&م`) | RFC §7 — مسار RFC/bugfix مستقل |
| `concurrency_return_send` | **F-OWN-002** (return traversal) | RFC §7 — مسار RFC/bugfix مستقل |

> لم تُخلط مع R3-B — نفس تصنيف RFC §6/§7 حرفيًا.

### 4.2 `ownership_stress_tests` — 3 فشل (F-EX)

| الاختبار | ملاحظة |
|----------|--------|
| `stress_borrow_conflict_complex` | &س ثم &م س في nesting — سلوك كامل-المتغير legacy |
| `stress_complex_if_else_ownership` | نقل في فروع شرطية مركّبة |
| `stress_function_return_with_ownership` | return لبنية غير-Copy عبر دالة |

### 4.3 `ownership_memory_safety` — 2 فشل (F-EX)

| الاختبار | ملاحظة |
|----------|--------|
| `memory_dangling_reference_scope` | مرجع يخرج من scope — يرتبط بخطة Phase 4 TODO (check_dangling_reference) |
| `memory_dangling_reference_return` | إرجاع مرجع لمحلي |

### 4.4 `ownership_edge_cases` — 9 فشل (F-EX)

| الاختبارات |
|-----------|
| `edge_borrow_mut_then_mut`, `edge_borrow_mut_then_shared`, `edge_borrow_shared_then_mut`, `edge_borrow_while_mutable` |
| `edge_copy_type_in_struct` |
| `edge_dangling_reference_from_function`, `edge_dangling_reference_in_struct` |
| `edge_return_borrow_invalid`, `edge_return_move` |

### 4.5 `ownership_type_safety` — 3 فشل (F-EX)

| الاختبارات |
|-----------|
| `type_generic_function`, `type_result_unwrap`, `type_trait_bounds_copy` |

---

## 5. الطبقات المُغطاة (Layers Covered)

التقرير يغطي كل الطبقات المطلوبة في B.5:

| الطبقة | غطّتها الحزم |
|--------|-------------|
| Place | `ownership_r3b` (T1–T9) + `r3b_b4_real_spans_survive_parser_normalizer_convert` |
| Borrow registration | `ownership_r3b` T1–T6 + `ownership_borrow` 5/5 |
| Read / Write / Move | `ownership_r3b` T7–T14 + `ownership_move` 3/3 |
| Drop | `ownership_memory_safety` (double_free ×2, leak ×2) |
| Reborrow | `ownership_r3b` T15/T16 + B.4 liveness |
| Last-use (NLL) | `ownership_r3b` T11/T15/T16 + `edge_lifetime_nll_basic` |
| Scope exit / dangling | `ownership_memory_safety` (26/28) |
| Nested field | `ownership_r3b` T2/T8 |
| Index / Deref | `ownership_r3b` (b4 span test) + `ownership` 118 |
| Shadowing | `ownership` 118/118 (بدون كسر) |

---

## 6. الحكم والقرار (Verdict)

```
R3-B.5 accepted. Proceed to R3-B.6 (rustc invariant comparison).
No modification to the ownership model. All B.5-layer tests green or
pre-existing-only. Zero new regressions after the harness fix.
```

- **0 regressions جديدة** في النموذج بعد إصلاح harness.
- الـ pre-existing failures **محفوظة كتصنيف** (F-OWN-001/002 + F-EX) — لم تُلمس.
- البوابة الرئيسية `cargo test --lib` = **1225/1225** و `cargo check --lib` = clean.

---

## 7. التالي (Next)

- **R3-B.6** — مقارنة invariants المشتقة من rustc (borrow_set INSPIRE/ADAPT،
  places_conflict TAKE، kill_borrows_on_place TAKE، region inference DEFER،
  two-phase borrow DEFER، Polonius REJECT) على السيناريوهات P1–P9 + T-matrix.
- ثم **R3-B Final Report** قبل أي بدء بـ R4.
