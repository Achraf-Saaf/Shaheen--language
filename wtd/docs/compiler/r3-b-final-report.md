# R3-B — Access/Borrow State Machine: Final Report (التقرير الختامي)

> **دورة:** R3-B — Access/Borrow State Machine (بعد R2 closure)
> **التاريخ:** 2026-08-12
> **المصدر الرئيسي:** docs/compiler/r3-b-access-borrow-state-machine.md (RFC)
> **الحالة:** ✅ **مغلقة رسميًا (CLOSED)** — اعتماد المستخدم بتاريخ 2026-08-12:
> "أوافق على إغلاق R3-B رسميًا، وأعطي GO للمرحلة R4."
> **المستند المرجعي:** هذا التقرير هو **الـ baseline الرسمي** لمرحلة R4 —
> أي التعديلات في R4 لا يجوز أن تعيد إدخال: `is_borrowed` كـ state،
> variable-name based tracking، تعديل مباشر على `active_borrows`،
> kill-at-first-use، أو dummy `Location`.
> كل feature جديدة في R4 يجب أن تمر عبر القناة المعمارية الوحيدة:
> `Place → AccessKind → Location → active_borrows → liveness`.
> **البوابة الكبرى:** `cargo test --lib` = **1225 passed / 0 failed / 7 ignored** · `cargo check --lib` = **clean**

---

## 1. المشاكل الأصلية (Original Problems)

اكتُشفت تجريبيًا عبر 9 probes على الـ pipeline الكامل: **ليست أن `OwnershipSystem`
ضعيفة، بل أن الـ pass لا يربط المعلومات الصحيحة بالمحرك في الوقت الصحيح.**

| الحقيقة | الوصف |
|---------|-------|
| F5 | `visit_reference_expression` يبني borrow فقط إذا كان الهدف `Identifier` — `&متحرك كائن.أ` لا يُسجَّل أصلًا |
| F8 | `end_borrows_at_last_use` عند **كل** Identifier — kill-at-first-use |
| F7 | `can_use_variable` لا يفحص الاستعارات إطلاقًا |
| F6 | `is_borrowed: bool` مصدر حقيقة **ثانٍ** مستقل عن `active_borrows` |
| F9 | `compute_nll_borrow_ends`/`is_borrow_live_at` موجودة **غير موصولة** بالـ pipeline |
| F10 | `ref_holders: symbol→symbol` بلا borrow_id |

النتيجة التشخيصية: P2 (قراءة أثناء `&متحرك`) و P5 (كتابة الجذر أثناء borrow حقل)
و P8 (holder قديم بعد reborrow) كلها كانت `valid=true` خطأً.

---

## 2. القرارات المعمارية (Architecture Decisions)

| القرار | النتيجة |
|--------|---------|
| **قاعدة واحدة** | `AST Place → resolve Place → Access/Borrow API → OwnershipSystem → Borrow state` — لا يُسمح بمسار آخر |
| **D1** | `active_borrows + Place + lifetime` هي **مصدر الحقيقة الوحيد**؛ `is_borrowed` helper مشتق فقط |
| **D2** | فصل `register_borrow` (إنشاء) عن `check_access` (validation) عن `kill_borrows_on_access` (state transition) |
| **D3 (التوثيق)** | الـ state machine: Dead-borrow = write مسموح + cleanup؛ live-borrow = ERROR |
| **Q1** | liveness بـ (line+column) خلف `Location` abstract — `is_borrow_live_at()` الوحيدة للمقارنة |
| **Q2** | `is_borrowed: bool` أُزيل كـ state |
| **Q4** | API جديد مؤقتًا عبر compatibility layer — لا مسار ثانٍ |
| **borrow_set** | INSPIRE / ADAPT |
| **places_conflict** | TAKE (منقولة كما في rustc) |
| **kill_borrows_on_place** | TAKE (مبدأ rustc dataflow المستقل عن regioncx) |
| **region inference** | DEFER (لا Region Inference؛ liveness بالـ last-use) |
| **two-phase borrows** | DEFER |
| **Polonius** | REJECT |

---

## 3. R3-B.1 — Place lowering

- الهدف: إيصال Places الحقيقية (`Variable`/`Field`/`Index`/`ConstantIndex`/`Subslice`/`Downcast`/`Deref`) من المحلل إلى المحرك.
- إصلاحات: `visit_reference_expression` لم يعد يحصر الهدف بـ `Identifier` — يحلّل `&متحرك كائن.أ` إلى `Place::Field(كائن, أ)`.
- إثبات الـ spans: `r3b_b4_real_spans_survive_parser_normalizer_convert` — ReferenceExpression على السطور 4/5/9/10، FieldAccess 4/6/12، Index 8/9، Deref 11، وكل Identifier يحمل span حقيقي.

---

## 4. R3-B.2 — Borrow registration

- `&متحرك س` → `register_borrow(Place::Variable(س), Mutable, holder, loc)`.
- `&متحرك كائن.أ` → `register_borrow(Place::Field(كائن, أ), Mutable, holder, loc)`.
- **النتيجة:** T1–T6 خضراء (T1/T3/T4/T6 تعارض، T2/T5 valid).

---

## 5. R3-B.3 — Access pipeline (State Machine)

- `check_access(place, kind, loc)` + `kill_borrows_on_access(place, loc)` لكل Read/Write/Move/Drop.
- المبدأ (D2): الاستعارة الحية عند access = ERROR؛ غير الحية = مسموح + cleanup.
- **النتيجة:** T7–T14 + T16 خضراء؛ T15/P8 مؤجَّل إلى B.4 عمدًا (قرار Architect).

---

## 6. R3-B.4 — Liveness (Last-use)

- **الأساس:** `end_location = max(last_use(borrowed_place), last_use(holder))` مع القيد `loc > start`.
- **الجذران اللذان كشفا B.4 (مهمان):**
  1. **الأسماء:** مصادر الاختبار كانت تستخدم `اطبع ص` بدون أقواس = **خطأ parser** فتُسقَط العبارات ولا يُسجَّل last-use → التبديل لصيغة `اطبع(...)`.
  2. **LHS الإسناد:** `س = 5` كان يُزار كـ use بعد فحص الكتابة فيسجّل last_use عند موقع الكتابة ويشغّل `access_read` → identifier-LHS يمر عبر `resolve_and_assign` فقط، وplace-targets المركبة تستمر بزيارة البنية.
  3. **الـ harness:** `ownership_guard::run_ownership_pass` كان يستخدم `convert_program` (NullResolver → spans وهمية `(0,0)`) فكان `loc > start` لا يتحقق أبدًا → borrow حيّ للأبد. أُصلح إلى `convert_program_with_resolver` + `SourceManager` + `set_spans`.
- **النتيجة:** T15/P8 (old holder بعد reborrow = خطأ) أُعيد تفعيله وأخضر؛ T11/T16 (كتابة/reborrow بعد آخر استخدام = valid) خضراء بـ spans حقيقية؛ `inv_nll_01` في `--lib ownership` أخضر.

---

## 7. R3-B.5 — Full regression

- **المنهجية:** مقارنة الـ worktree الحالي ضد HEAD النظيف (`169ae0d`) عبر worktree منفصل؛ أي اختبار يختلف = regression.
- **النتيجة:** **0 regressions** بعد إصلاح harness الـ NLL. الـ 2 اللذان ظهرا كـ regressions
  (`stress_nll_complex_scenarios`, `edge_lifetime_nll_basic`) كانا بسبب dummy spans
  في الـ harness — أُصلحا جذريًا (test-only، بدون لمس النموذج) ثم أخضرا.
- **الـ pre-existing محفوظ:** F-OWN-001 (`&م` parser) + F-OWN-002 (return traversal)
  + F-EX (dangling/return/copy-inference/generic) — كلها خارج R3-B، مسارات مستقلة.
- **المرجع الكامل:** `docs/compiler/r3-b-5-regression.md`.

---

## 8. R3-B.6 — Differential مع rustc

- **المنهجية:** الـ 9 probes (RFC §2) + مصفوفة T كاملة (RFC §6) عبر `tests/ownership_r3b6.rs`
  بمصادر spans حقيقية، ومقارنة الحكم مع سلوك rustc.
- **النتيجة:** **21/21 parity** — صفر انحرافات داخل النطاق (لا conservative ولا unsound).
- **المرجع الكامل:** `docs/compiler/r3-b-6-rustc-invariant-differential.md`.

---

## 9. الاختبارات (Tests)

| الحزمة | النتيجة |
|--------|---------|
| `cargo test --lib` | **1225 / 0 / 7 ignored** |
| `cargo check --lib` | **clean** |
| `--test ownership_r3b` | **18 / 0** (T1–T16 + spans ×2) |
| `--test ownership_r3b6` | **21 / 0** (differential B.6) |
| `--lib ownership` | **118 / 0** (incl. INV-NLL-01) |
| `--test ownership_tests` | 8 / 0 |
| `--test ownership_borrow` | 5 / 0 |
| `--test ownership_move` | 3 / 0 |
| `--test ownership_concurrency` | 26 / 2 (F-OWN-001/002 — خارج النطاق) |
| `--test ownership_edge_cases` | 23 / 9 (F-EX — خارج النطاق) |
| `--test ownership_stress_tests` | 15 / 3 (F-EX — خارج النطاق) |
| `--test ownership_type_safety` | 29 / 3 (F-EX — خارج النطاق) |
| `--test ownership_memory_safety` | 26 / 2 (F-EX — خارج النطاق) |

---

## 10. المحدوديات (Known Limitations)

- لا Region Inference / NLL كامل / universal regions — liveness بـ `max(last_use(borrowed), last_use(holder))`.
- لا two-phase borrows (DEFER).
- لا Polonius (REJECT).
- `kill_loans_out_of_scope_at_location` (rustc الوحيد المحتاج لـ Region Inference) غير مطبَّق.
- الـ differential يغطي probes + T-matrix؛ ليس إثبات تكافؤ كامل مع rustc على كل الشيفرة.

---

## 11. فجوات الـ ownership المتبقية (Remaining Ownership Gaps)

| الفجوة | التصنيف | المسار المقترح |
|--------|---------|----------------|
| `&م` غير مقروء من parser | F-OWN-001 | RFC/bugfix مستقل |
| return traversal لبنى غير-Copy / Send | F-OWN-002 | RFC/bugfix مستقل |
| dangling-reference عبر scope و return | F-EX (Phase 4 TODO `check_dangling_reference`) | خطة مستقلة |
| استدلال Copy للبنى (struct copy) | F-EX | مسار مستقل |
| type-safety للأجناس/enum/match | F-EX | مسار مستقل |
| full NLL / Polonius / two-phase | RFC §7 | خارج R3-B |

---

## 12. الخلاصة (Verdict)

```
R3-B complete. Access/Borrow State Machine delivered and certified:
- Place-based borrow registration, access state machine, and last-use liveness
  wired through the full pipeline with REAL source spans.
- 21/21 rustc differential parity (P1..P9 + T-matrix).
- 0 new regressions; pre-existing F-OWN-001/002 + F-EX preserved out-of-scope.
- Main gate: 1225/1225 lib tests, cargo check clean.
Ready for R4 — to start only after this report is accepted.
```

---

## 13. ملحق — شهادة الـ Ownership R4-FINAL (Ownership Certification — 2026-08-15)

> **هذا الملحق محدِّث ولا يمسّ أرقام الأساس التاريخية أعلاه (2026-08-12).** المرجع الكامل للشهادة:
> `docs/compiler/r4-0-gap-analysis.md` §0.3.

### 13.1 رحلة الإغلاق (من 19 فشلًا إلى الصفر)

| البند | الحالة | التاريخ |
|-------|--------|---------|
| R3-B — Access/Borrow State Machine | ✅ CLOSED (baseline) | 2026-08-12 |
| R4-B — أنماط منشئات الطابق · R7 — النقل الشرطي | ✅ CLOSED | 2026-08-14 |
| R5 — dangling return · R6 — dangling escape | ✅ CLOSED (تحقّق) | 2026-08-15 |
| R1 — return double-visit · R2 — `&م` · R3 — Copy للبنى | ✅ CLOSED | 2026-08-15 |
| R7.1 — استهلاك الـ match | ✅ **NOT A BUG** (قراءة، عقد §4.2) | 2026-08-15 |
| R8 — اشتقاق Copy للتعدادات (§3.9) | ✅ CLOSED (correctness fix) | 2026-08-15 |

### 13.2 بوابة التثبيت النهائية (توقيع 2026-08-15)

| البوابة | النتيجة |
|---------|---------|
| `cargo test --lib` | **1225 / 0 / 7 ignored** |
| `ownership_r4_gates` · `ownership_r8_gates` | **15/15 · 4/4** |
| `ownership_r3b` · `ownership_r3b6` | **18/18 · 21/21** |
| `ownership_type_safety` · `ownership_memory_safety` | **32/32 · 28/28** |
| `ownership_edge_cases` · `ownership_stress_tests` · `ownership_concurrency` | **32/32 · 18/18 · 28/28** |

### 13.3 الادعاء الرسمي (الدقة المطلوبة في أي عرض خارجي)

نموذج ملكية شاهين **متماسك ومختبر ضمن النموذج المعتمد** (قناة
`Place → AccessKind → Location → active_borrows → liveness` + الثوابت)، مع differential
مع rustc حيث قررنا الاقتباس (r3-b-6: 21/21). **ليس** «ملكية كاملة مثل Rust» وليس إثبات
تكافؤ شامل. المحدوديات (لا Region Inference، لا two-phase، لا Polonius، لا إثبات شامل)
موثقة في §10 أعلاه وتبقى سارية.

### 13.4 قرار التجميد (freeze)

- **لا R9 الآن:** لا توجد فجوة ملكية مفتوحة بحسب الاختبارات؛ لا يُنشأ عمل مصطنع لرقم في خطة قديمة.
- **لا مزيد من تعديلات الـ ownership semantics** في الشجرة؛ التغيير الدلالي التالي عبر RFC/ADR
  جديد معتمد، يتبعه baseline للاختبارات قبل أي تعديل.
- أرقام §13.2 خط أساس رسمي **غير قابل للانخفاض**؛ أي انحدار = bug.
