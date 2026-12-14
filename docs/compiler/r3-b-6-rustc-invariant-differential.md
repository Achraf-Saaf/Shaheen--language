# R3-B.6 — Differential vs rustc Invariants (مقارنة مع سلوك rustc)

> **مرحلة:** R3-B.6 — مقارنة مع invariants المشتقة من rustc (RFC §5 R3-B.6)
> **التاريخ:** 2026-08-12
> **المرجع:** docs/compiler/r3-b-access-borrow-state-machine.md §5 R3-B.6 + §9
> **المرجع التنفيذي:** tests/ownership_r3b6.rs (differential harness, 21 اختبار)
> **الحالة:** ✅ **مكتمل — 21/21 parity مع rustc** على P1–P9 + مصفوفة T كاملة

---

## 1. المنهجية (Methodology)

B.6 هو **differential**: نفس السيناريو يُمرَّر عبر الـ pipeline الكامل لـ Shahin
(parser → normalizer → convert → semantic → `OwnershipPass`) بمصادر spans **حقيقية**
(harness بنمط B.4 — `convert_program_with_resolver` + `SourceManager`)، ويُقارن
الحكم (`valid`/`invalid`) بما يتوقعه rustc من نفس الشيفرة.

قاعدة التصنيف:

| النتيجة | الحكم |
|---------|-------|
| Shahin = rustc | ✅ **parity** |
| Shahin يرفض ما يقبله rustc | ⚠️ **conservative** (مسموح، يُوثَّق) |
| Shahin يقبل ما يرفضه rustc | 🔴 **unsound** (يجب إصلاحه / يُعلَّم) |

الـ harness الجديد `tests/ownership_r3b6.rs` يعيد استخدام نفس بنية
`ownership_r3b::run_ownership_pass_with_spans` (نقطة التحقق B.4: الـ locations
الحقيقية تتدفق عبر `pass.set_spans` إلى محرك الـ liveness).

---

## 2. الـ 9 Probes (جدول RFC §2) — النتائج

| # | السيناريو | rustc | Shahin | الحكم |
|---|-----------|-------|--------|-------|
| P1 | `&متحرك س` مرتين | خطأ | invalid | ✅ parity |
| P2 | قراءة `س` أثناء `&متحرك س` | خطأ | invalid | ✅ parity |
| P3 | كتابة `س` أثناء `&متحرك س` | خطأ | invalid | ✅ parity |
| P4 | كتابة `كائن.ب` أثناء `&متحرك كائن.أ` | صحيح | valid | ✅ parity |
| P5 | إعادة تعيين `كائن` أثناء `&متحرك كائن.أ` | خطأ | invalid | ✅ parity |
| P6 | إعادة استعارة بعد آخر استخدام | صحيح | valid | ✅ parity |
| P7 | كتابة أثناء `&س` (shared) | خطأ | invalid | ✅ parity |
| P8 | استخدام holder قديم بعد reborrow | خطأ | invalid | ✅ parity |
| P9 | قراءة `كائن.ب` أثناء `&متحرك كائن.أ` | صحيح | valid | ✅ parity |

**9/9 parity — صفر انحرافات** في الـ probes.

---

## 3. مصفوفة T كاملة (RFC §6) — النتائج

| # | السيناريو | rustc | Shahin | الحكم |
|---|-----------|-------|--------|-------|
| T1 | `&متحرك كائن.أ` مرتين | خطأ | invalid | ✅ |
| T2 | `&متحرك كائن.أ` ثم `&متحرك كائن.ب` | صحيح | valid | ✅ |
| T3 | `&متحرك كائن.أ` ثم `&متحرك كائن` | خطأ | invalid | ✅ |
| T4 | `&متحرك كائن` ثم `&متحرك كائن.أ` | خطأ | invalid | ✅ |
| T5 | `&كائن.أ` ثم `&كائن.أ` | صحيح | valid | ✅ |
| T6 | `&متحرك كائن.أ` ثم `&كائن.أ` | خطأ | invalid | ✅ |
| T7 (P5) | كتابة الكائن أثناء borrow حقل | خطأ | invalid | ✅ (r3b_t7) |
| T8 (P4) | كتابة حقل منفصل | صحيح | valid | ✅ (r3b_t8) |
| T9 | كتابة نفس الحقل المستعار | خطأ | invalid | ✅ (r3b_t9) |
| T10 | كتابة ثم deref لاحق | خطأ | invalid | ✅ (r3b6_t10) |
| T11 | طبعتان ثم كتابة | صحيح | valid | ✅ (r3b6_t11) |
| T12 (P2) | قراءة أثناء `&متحرك` | خطأ | invalid | ✅ (r3b_t12) |
| T13 | deref بعد `&متحرك` | صحيح | valid | ✅ (r3b6_t13) |
| T14 | قراءة أثناء `&` | صحيح | valid | ✅ (r3b6_t14) |
| T15 (P8) | holder قديم بعد reborrow | خطأ | invalid | ✅ (r3b6_t15) |
| T16 (P6) | reborrow بعد آخر استخدام | صحيح | valid | ✅ (r3b6_t16) |

**16/16 parity** — T15/T16/T11 تعمل عبر liveness الحقيقي (مصادر spans حقيقية).

---

## 4. Invariant dispositions (قرارات RFC §9 — مُثبَّتة)

| الـ invariant | القرار | الحالة في التطبيق |
|---------------|--------|-------------------|
| `borrow_set` | **INSPIRE / ADAPT** | ✅ `active_borrows` كخريطة borrow_id → `Borrow { place, kind, holder, end }` (مدخل بـ `register_borrow`/`borrow_mutable`/`borrow_shared`) |
| `places_conflict` | **TAKE** | ✅ `places_conflict(place, place, AccessDepth, bias)` منقولة كما في rustc (`ownership.rs`) وتستخدم في فحص التعارض والـ kill |
| `kill_borrows_on_place` | **TAKE** | ✅ مبدأ rustc dataflow مستقل عن regioncx — `kill_borrows_on_access(place, loc)` مع `places_conflict(NoOverlap)` |
| `region inference` | **REJECT/DEFER** | ✅ لا Region Inference؛ liveness بحدود `end = max(last_use(borrowed), last_use(holder))` (RFC §5 R3-B.4) |
| two-phase borrows | **DEFER** | ✅ غير مطبَّقة — مسجلة كمحدودية مستقبلية |
| Polonius | **REJECT** | ✅ غير مطبَّق — غير مطلوب ضمن النطاق (RFC §7) |

> كل هذه القرارات لم تتغير في B.6 — B.6 يثبت أن التطبيق **يتطابق مع سلوك rustc**
> على نفس السيناريوهات دون الحاجة لأيٍّ من البنى المؤجَّلة/المرفوضة.

---

## 5. الانحرافات الموثّقة (Deviations)

### 5.1 داخل نطاق B.6 (probes + T-matrix)

**صفر انحرافات** — 21/21 parity. لا conservative ولا unsound داخل الـ differential.

### 5.2 خارج نطاق B.6 (مسجلة كحدود — RFC §7 + تقرير B.5)

هذه **ليست** انحرافات في النموذج؛ هي قيود سابقة الوجود مُدارة في مسارات مستقلة
(لم تُلمس في R3-B):

| المجموعة | السبب | المسار |
|----------|-------|--------|
| `concurrency_data_race_prevention_two_mutable` | F-OWN-001 — parser لا يفكك `&م` | مسار RFC/bugfix مستقل |
| `concurrency_return_send` | F-OWN-002 — return traversal لبنية Send | مسار RFC/bugfix مستقل |
| dangling-reference عبر scope / return (memory_safety ×2, edge_cases ×2) | فجوة check_dangling_reference (Phase 4 TODO) | خطة مستقلة |
| `&م` في 4 اختبارات edge_cases | F-OWN-001 | مسار مستقل |
| struct copy-inference (edge_copy_type_in_struct) | فجوة استدلال Copy للبنى | مسار مستقل |
| generic/enum/match type-safety ×3 | قيود type-level | مسار مستقل |

> المرجع الكامل: `docs/compiler/r3-b-5-regression.md` §4 — الحالات نفسها محفوظة
> بتصنيف F-OWN-001/002 + F-EX.

---

## 6. الحكم (Verdict)

```
R3-B.6 accepted. Rustc invariant comparison complete:
- 21/21 differential parity on P1..P9 + full T-matrix (real spans, B.4 harness).
- borrow_set INSPIRE/ADAPT, places_conflict TAKE, kill_borrows_on_place TAKE,
  region inference DEFER, two-phase DEFER, Polonius REJECT — all upheld.
- Zero new deviations inside scope; pre-existing F-OWN/F-EX preserved out-of-scope.
```

- ✅ **صفر انحرافات** داخل نطاق الـ differential.
- ✅ الـ 9 probes (RFC §2) و مصفوفة T (RFC §6) كلها مطابقة لسلوك rustc.
- ✅ قيود الـ RFC §7 محفوظة (region inference DEFER، two-phase DEFER، Polonius REJECT).
- ✅ لا تعديل على نموذج الـ ownership في B.6 — فقط differential test جديد.

---

## 7. التالي (Next)

- **R3-B Final Report** — تقرير الإغلاق الكامل (المشاكل الأصلية، القرارات المعمارية،
  B.1–B.6، الاختبارات، المحدوديات، فجوات الـ ownership المتبقية) قبل أي بدء بـ R4.
- **R3-B CLOSED** — اعتماد المستخدم 2026-08-12. R4 يبدأ بـ **R4.0 RFC/Gap Analysis**
  فقط (لا تنفيذ قبل اعتماد RFC). الـ baseline الرسمي: `docs/compiler/r3-b-final-report.md`.
