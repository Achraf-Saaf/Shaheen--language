# RFC: R3-B — Access/Borrow State Machine (State Machine للوصول والاستعارة)

> **دورة R3-B (بعد R2 closure)** — RFC/Design أولًا، ثم Place lowering، ثم تسجيل الاستعارات،
> ثم Access pipeline، ثم liveness. **لا يُكتب كود تنفيذ قبل اعتماد هذا الـ RFC وتثبيت baseline للاختبارات.**
> الهدف: نقل إدارة حياة الـ borrow من **قرار مبني على أسماء المتغيرات** إلى **قرار مبني على
> `Place` + program location**، دون جلب Region Inference أو Polonius من rustc_borrowck.

| الحقل | القيمة |
|--------|--------|
| **المرحلة** | R3-B — Access/Borrow State Machine |
| **نوع الوثيقة** | RFC (Request for Comments) — المرحلة 1 |
| **التاريخ** | 2026-08-10 |
| **المرجع** | v0.13-r2-reproducible (`169ae0d`) + Rust 1.94.1 (rustc_borrowck: borrow_set.rs / places_conflict.rs / dataflow.rs) |
| **الحالة** | ✅ **معتمد رسميًا (Approved)** — قرار الـ Architect بتاريخ 2026-08-10 |
| **المعتمد عليه** | R2 closure + خطوات التشخيص التجريبية (9 probes على الـ pipeline الكامل) |

---

## 1. الملخص (Summary)

المشكلة الأساسية المكتشفة تجريبيًا: **ليست أن `OwnershipSystem` ضعيفة، بل أن الـ pass
لا يربط المعلومات الصحيحة بالمحرك في الوقت الصحيح.** الـ engine يملك Place model كاملًا
و`places_conflict` و`borrow_shared`/`borrow_mutable` التي تقبل `Place`، لكن الـ pass يمرر
دائمًا `Place::Variable` ولا يسجل استعارات الحقول/الفهارس أصلًا.

R3-B يحوّل إدارة حياة الاستعارة إلى **State Machine موحّدة** مبنيّة على:
`Place` + `AccessKind` + liveness محسوبة من **آخر استخدام** (last-use)، وكل ذلك
**بدون Region Inference** — نأخذ من Rust الخوارزميات المستقلة (places_conflict,
kill_borrows_on_place principle) وليس البنية كاملة.

**قاعدة معمارية واحدة تُثبَّت هنا ولا يُسمح بمسار آخر:**

```
AST Place
   ↓
resolve Place            (المحلّل → Place حقيقي: Variable / Field / Index / Deref / ...)
   ↓
Access/Borrow API        (register_borrow / access_place / check_access / kill_borrows_on_access)
   ↓
OwnershipSystem
   ↓
Borrow state             (active_borrows + Place + lifetime — مصدر الحقيقة الوحيد)
```

**ممنوع:** أي مسار يعدّل `is_borrowed` أو `active_borrows` مباشرةً خارج هذه الـ API.

---

## 2. الوضع الحالي — حقائق مؤكدة من الكود (Current State)

| # | الحقيقة | الموقع |
|---|---------|--------|
| F1 | `Place` enum كامل موجود: Variable / Field / Index / ConstantIndex / Subslice / Downcast / Deref | `ownership.rs:64-97` |
| F2 | `places_conflict(borrow_place, access_place, access_depth, bias)` موجود — بلا استدعاء في مسار القراءة | `ownership.rs:177-237` |
| F3 | `borrow_shared`/`borrow_mutable` يقبلان `Place` ويفحصان `places_conflict(Deep, Overlap)` — لكن الـ pass يمرر `Place::Variable` فقط عبر `borrow()` | `ownership.rs:1560-1572, 1575, 1661` |
| F4 | `can_borrow_field`/`borrow_field` موجودان لكنهما **يُستدعيان في الاختبارات فقط** — غير موصولين بالـ pass | `ownership.rs:2420-2490` |
| F5 | `visit_reference_expression` يبني borrow فقط إذا كان الهدف `Identifier` — `&متحرك كائن.أ` لا يُسجَّل أصلًا | `ownership_pass.rs:584-592` |
| F6 | `is_borrowed: HashMap<LocalId, bool>` علم كامل-المتغير — مصدر حقيقة **ثانٍ** مستقل عن active_borrows | `ownership.rs` (استخدامات في can_mutate_variable 1962، end_borrow 1792) |
| F7 | `can_use_variable` لا يفحص الاستعارات إطلاقًا — يفحص moved/dropped فقط | `ownership.rs:1801-1833` |
| F8 | `end_borrows_at_last_use` يُستدعى عند **كل** Identifier (kill-at-first-use) | `ownership_pass.rs:531-547` |
| F9 | `compute_nll_borrow_ends` (2239) + `is_borrow_live_at` (2207) + `update_borrow_end` (2226) موجودة وغير موصولة بالـ pipeline | `ownership.rs:2186-2275` |
| F10 | `ref_holders: HashMap<SymbolId, Vec<SymbolId>>` خريطة symbol→symbol بلا borrow_id | `ownership_pass.rs:38` |
| F11 | Rust `kill_borrows_on_place` **مستقل تمامًا عن regioncx** — يستخدم local_map + places_conflict(NoOverlap) فقط | rustc dataflow.rs:467-508 |
| F12 | Rust `kill_loans_out_of_scope_at_location` — الوحيد المحتاج لـ Region Inference | rustc dataflow.rs:446-465 |

### الأدلة التجريبية (9 probes على الـ pipeline الكامل)

| # | السيناريو | Rust يتوقع | Shahin الحالي | بعد R3-B |
|---|-----------|-----------|---------------|----------|
| P1 | `&متحرك س` مرتين (syntax صحيح) | خطأ | **valid=false** ✓ | ✓ |
| P2 | قراءة `س` أثناء `&متحرك س` | خطأ | **valid=true** ✗ | **false** |
| P3 | كتابة `س` أثناء `&متحرك س` | خطأ | **valid=false** ✓ | ✓ |
| P4 | كتابة `كائن.ب` أثناء `&متحرك كائن.أ` | صحيح | valid=true (صدفة) | true (منطقي) |
| P5 | إعادة تعيين `كائن` أثناء `&متحرك كائن.أ` | خطأ | **valid=true** ✗ | **false** |
| P6 | إعادة استعارة بعد آخر استخدام | صحيح | valid=true ✓ | ✓ |
| P7 | كتابة أثناء `&س` | خطأ | valid=false ✓ | ✓ |
| P8 | استخدام holder قديم بعد reborrow | خطأ | **valid=true** ✗ | **false** |
| P9 | قراءة `كائن.ب` أثناء `&متحرك كائن.أ` | صحيح | valid=true | true |

---

## 3. قرارات التصميم (Design Decisions)

### D1 — مصدر الحقيقة الوحيد (Single Source of Truth)

**القرار: `active_borrows` + `Place` + `lifetime` هي الحقيقة الوحيدة.**
- `is_borrowed` كـ **state مستقل يُزال**. يُبقى فقط كـ **helper مشتق** `is_borrowed(local_id)`
  للتشخيص/التوافق — لا يُخزَّن ولا يُعدَّل مباشرة.
- كل تغيير في حالة الاستعارة يمر عبر `register_borrow` / `access_place` /
  `kill_borrows_on_access` / `exit_scope`.
- أي كود يعدّل `active_borrows` أو `is_borrowed` مباشرة خارج هذه الـ API = انتهاك معماري.

### D2 — `AccessKind` منفصل عن Validation

**القرار: فصل ثلاث عمليات:**

1. `register_borrow(place, kind, holder, loc) -> Result<usize, _>` — إنشاء استعارة مع فحص تعارض.
2. `check_access(place, kind, loc) -> Result<(), _>` — **تحقق** (validation) فقط، لا يغيّر حالة.
3. `kill_borrows_on_access(place, kind)` — **انتقال حالة** (state transition) فقط: cleanup.

العلاقة الحاسمة التي اعتمدها الـ Architect:

```
borrow حي عند loc؟
    │
    ├── نعم → conflict → ERROR      (check_access)
    │
    └── لا  → access مسموح
                ↓
             cleanup                 (kill_borrows_on_access)
```

**الكتابة لا "تقتل" الاستعارة.** إن كانت الاستعارة حيّة عند الكتابة = **خطأ**.
إن لم تكن حيّة (انتهى آخر استخدامها) = الوصول مسموح ثم cleanup.

### D3 — قواعد `check_access` لكل `AccessKind`

| Access | قاعدة التعارض | التشخيص |
|--------|--------------|----------|
| `Read` | `b.kind == Mutable && places_conflict(b.place, place, Deep, Overlap) && is_borrow_live_at(b, loc)` | `UseWhileBorrowed` |
| `Write` | `places_conflict(b.place, place, Deep, Overlap) && is_borrow_live_at(b, loc)` لأي kind | `MutateWhileBorrowed` |
| `Move` | مثل `Write` (لا نقل من مكان مُعار) | `MoveWhileBorrowed` |
| `Drop` | أي b يتراكب | `DropWhileBorrowed` |

### D4 — `kill_borrows_on_access` (نقل المبدأ من Rust dataflow.rs:467-508)

- `Write`/`Move` على `place`: اقتل كل b حيث
  `places_conflict(b.place, place, Deep, PlaceConflictBias::NoOverlap)` — التعارض **المؤكد** فقط.
  - كتابة `س` تقتل استعارات `س` و`س.أ` و`س.ب`.
  - كتابة `س.أ` لا تقتل `س.ب`.
- `Read`: لا يقتل شيئًا.
- `Drop`: يتكفل به `exit_scope` (موجود، `ownership.rs:991`).
- **مبدأ Rust المستورد**: `kill_borrows_on_place` خالٍ من regioncx (F11). Region inference
  في Rust محصور بـ `kill_loans_out_of_scope_at_location` (F12) — وهذا **خارج نطاقنا**.

### D5 — Liveness عبر `Location` abstract + `is_borrow_live_at`

**القرار: لا نربط الـ engine بتفاصيل (line, column) مباشرة في كل مكان.**

```
Location            (موقع ترتيبي abstract)
 ├── line: usize
 └── column: usize
```

- `is_borrow_live_at(borrow: &Borrow, location: &Location) -> bool` هي **الدالة الوحيدة**
  التي تقارن المواقع.
- الفائدة المعمارية: الانتقال لاحقًا من AST locations إلى MIR locations لا يتطلب إعادة
  تصميم `OwnershipSystem` — فقط تغيير مصدر `Location`.

**حساب end_location (نموذج أولي، يُختبر باختبارات حدودية قبل اعتماده نهائيًا):**

```
end_location = max( last_use(borrowed_place.root_variable()),
                    last_use(holder) )
```

**اختبارات حدودية إلزامية قبل اعتباره نهائيًا** (§6 — مجموعة الاختبارات الحدودية H1..H6):
- H1: borrow بلا holder واضح (نقل الـ borrow مباشرة).
- H2: holder يُعاد تعيينه.
- H3: holder يخرج من scope.
- H4: nested scopes.
- H5: عدة holders لنفس المتغير.
- H6: borrow داخل شرط/loop.

> ⚠️ `max(last_use(var), last_use(holder))` ممتاز كنموذج أولي، لكن يجب ألا نفترض أنه يعادل
> Rust NLL في كل بنية تحكم — الاختبارات الحدودية تحدد ذلك، لا الافتراض.

### D6 — `ref_holders` تصبح رابطات borrow_id

- الحالي: `ref_holders: HashMap<SymbolId, Vec<SymbolId>>` (F10).
- الجديد: `holder_borrows: HashMap<SymbolId, Vec<usize>>` — holder symbol → borrow_ids.
- الـ Deref check (`check_dangling_use`): يستعلم `is_borrow_live_at(borrow_id, loc)` بدل
  فحص moved/dropped فقط. استعارة مقتولة → "استخدام مرجع بعد انتهاء استعارته".

### D7 — Q4: التوافق المؤقت عبر compatibility layer

- الواجهات القديمة (`borrow`, `can_mutate_variable`, `can_use_variable`, ...) تبقى **مؤقتًا**
  كـ **compatibility layer** تستدعي الـ API الجديد.
- **ممنوع**: أن يصبح القديم "مسار ownership ثانٍ" بمنطق مستقل.
- بعد انتقال الـ pass بالكامل إلى الـ API الجديد: القديم يصبح **wrapper** ثم **deprecated**
  ثم **يُزال** — مرحلة تنظيف موثقة في R3-B.5.

### D8 — قرارات الـ mining (مثبّتة)

| عنصر rustc | القرار | الأساس |
|------------|--------|--------|
| `borrow_set` | **INSPIRE/ADAPT** | لا ننسخ بنيته، نأخذ مبدأ التسجيل المفتاحي بالموقع |
| `places_conflict` | **TAKE** | موجود أساسًا في Shahin — يُكمل بالحالات الناقصة |
| `kill_borrows_on_place` | **TAKE** | region-free مُثبت (F11) — أساس D4 |
| `region_inference` | **DEFER** | لم نحتجها لأي probe |
| `two-phase borrows` | **DEFER** | لم نثبت الحاجة |
| `Polonius` | **REJECT** | خارج النطاق تمامًا |

> الهدف: Shahin يأخذ **algorithms من Rust، وليس architecture Rust كاملة**. لا نُحوّل
> Shahin إلى نسخة مصغرة من rustc_borrowck (NLL + region inference + universal regions +
> Polonius ...) — ذلك يحوّل مشكلة صغيرة إلى compiler داخل compiler.

---

## 4. مواصفة الـ State Machine

```
register_borrow(place, kind, holder, loc)  ──────────────────►  ACTIVE
                                                                   │
    ┌──────────────────────────────────────────────────────────────┤
    │                                                              │
exit_scope(scope_id)                                        kill_borrows_on_access
(kill borrows of scope +          ┌─────────────────┐      (Write/Move, NoOverlap)
 child reborrows)                 │      ACTIVE     │              │
        │                         │ { borrow_id,    │              │
        ▼                         │   place, kind,  │              ▼
      ENDED                       │   scope_id,     │           ENDED
                                  │   holder_id,    │
                                  │   end_location  │
                                  └────────┬────────┘
                                           │
                                  (استعلام فقط، بلا تغيير)
                                           ▼
                               is_borrow_live_at(b, loc)
                                           │
                              ┌────────────┴────────────┐
                              │                         │
                            حيّ                       ميت
                              │                         │
                              ▼                         ▼
                     check_access → ERROR          access مسموح
                                                  (ثم cleanup)
```

**القاعدة الذهبية:** `is_borrow_live_at` **لا يغيّر الحالة** — هو استعلام خالص.
تغيير الحالة حصري عبر `register_borrow` / `kill_borrows_on_access` / `exit_scope`.

---

## 5. خطة التنفيذ المرحلية (R3-B.1 → R3-B.6)

> كل مرحلة خضراء ومستقلة، ولكل مرحلة **بوابة قبول** (اختباراتها السلبية تنجح).
> إذا فشلت مرحلة (مثل B.3) نستطيع عزل: Place lowering؟ borrow registration؟ access
> checking؟ liveness؟ — بدل كتلة تغييرات في ownership.rs يصعب تشخيصها.

### R3-B.1 — Place lowering (أولًا وقبل أي liveness)

- ضمان تحويل `س` / `كائن` / `كائن.أ` / `كائن.ب` / `*ص` إلى
  `Place::Variable` / `Place::Field` / `Place::Deref` في الـ pass.
- **لماذا أولًا**: إدخال liveness بينما `&متحرك كائن.أ` لا يزال يتحول إلى `Variable(كائن)`
  أو لا يصل للمحرك أصلًا = خلط مشكلتين.

### R3-B.2 — Borrow registration

- `&متحرك س` → `register_borrow(Place::Variable(س), Mutable, holder, loc)`.
- `&متحرك كائن.أ` → `register_borrow(Place::Field(كائن, أ), Mutable, holder, loc)`.
- **البوابة**: الاختبارات 1–6 (قسم §6) — قبل لمس القراءة/liveness.
- عند النجاح: engine + Place + borrow registration أصبحوا **متصلين فعليًا**.

### R3-B.3 — Access pipeline

- إدخال `check_access(place, kind, loc)` + `kill_borrows_on_access(place, loc)` لـ Read/Write/Move/Drop.
- **البوابة**: الاختبارات 7–14 + 16 (T15 ⏭️ مؤجَّل إلى B.4) — يصلح P2/P5/P7.
- المبدأ المعتمد (D2): الاستعارة الحية عند access = ERROR؛ غير الحية = مسموح + cleanup.
- **قرار معتمد (Architect, 2026-08-10)**: T15/P8 هو اختبار **عابر للمراحل** ولا يُجعل
  أخضر في B.3. السبب: الـ invariant الصحيح `end_location = max(last_use(borrowed_place),
  last_use(holder))` هو مسؤولية B.4 liveness وليست `check_access()`/`kill_borrows_on_access()`.
  إجبار T15 على النجاح في B.3 = إدخال B.4 مبكرًا وكسر فصل المراحل.
  لهذا تُكتب B.4 أولًا (بوابة = T15 + H1–H6 + الـ 9 probes) ثم يُرفع الإهمال عن T15.

### R3-B.4 — Last-use / liveness

- توصيل `compute_nll_borrow_ends` → `end_location` → `is_borrow_live_at` في الـ pipeline.
- **البوابة**: الاختبارات الحدودية H1–H6 + T15 (المؤجَّل من B.3) + الـ 9 probes كاملة.
- `end_location = max(last_use(borrowed_place), last_use(holder))` — نموذج أولي
  يُثبَّت أو يُعدَّل وفق H1–H6.

### R3-B.5 — Full regression

- كل الاختبارات القائمة خضراء + `cargo test --lib` + parity + certify.
- تحويل القديم إلى wrapper → deprecated، وتوثيق خطوات الإزالة.

### R3-B.6 — مقارنة مع invariants المشتقة من rustc

- مطابقة نتائج R3-B مع سلوك rustc على نفس السيناريوهات (differential).
- توثيق أي انحراف (conservative/unsound) كمسجل.

---

## 6. مصفوفة الاختبارات السلبية (تُكتب قبل أي تعديل كود)

### المرحلة B.2 — تسجيل الاستعارات (بوابة)

| # | الحالة | المتوقع |
|---|--------|---------|
| T1 | `&متحرك كائن.أ` مرتين | BorrowConflict |
| T2 | `&متحرك كائن.أ` ثم `&متحرك كائن.ب` | **valid** (disjoint) |
| T3 | `&متحرك كائن.أ` ثم `&متحرك كائن` | BorrowConflict |
| T4 | `&متحرك كائن` ثم `&متحرك كائن.أ` | BorrowConflict |
| T5 | `&كائن.أ` ثم `&كائن.أ` | **valid** (shared+shared) |
| T6 | `&متحرك كائن.أ` ثم `&كائن.أ` | BorrowConflict |

### المرحلة B.3 — Access checking (بوابة)

| # | الحالة | المتوقع |
|---|--------|---------|
| T7 | `&متحرك كائن.أ` ثم `كائن = صف{..}` | خطأ (P5) |
| T8 | `&متحرك كائن.أ` ثم `كائن.ب = 5` | **valid** (P4) |
| T9 | `&متحرك كائن.أ` ثم `كائن.أ = 5` | خطأ |
| T10 | `&متحرك س` ثم `س = 5` ثم `اطبع *ص` | خطأ |
| T11 | `&متحرك س`؛ `اطبع ص`؛ `اطبع ص`؛ `س = 5` | **valid** (two-print) |
| T12 | `&متحرك س` ثم `اطبع س` | خطأ (P2) |
| T13 | `&متحرك س` ثم `اطبع *ص` | **valid** |
| T14 | `&س` ثم `اطبع س` | **valid** (shared read) |
| T15 | `&متحرك س`؛ `اطبع *ب`؛ `&متحرك س`؛ `اطبع *ب` | ⏭️ **مؤجَّل إلى B.4** (P8) — عابر للمراحل |
| T16 | `&متحرك س`؛ `اطبع *ب`؛ `&متحرك س` | **valid** (P6) — مُبكَّر إلى B.3 |

> **ملاحظة البوابة**: T15/P8 مُهمَل (`#[ignore]`) في B.3 عمدًا — قرار Architect معتمد
> (انظر §5 R3-B.3). يُرفع الإهمال بعد تحقيق B.4 liveness.

### المرحلة B.4 — Liveness (بوابة)

| # | الحالة | المتوقع |
|---|--------|---------|
| T15 | `&متحرك س`؛ `اطبع *ب`؛ `&متحرك س`؛ `اطبع *ب` | خطأ (P8) — أُعيد تفعيله هنا |
| H1 | borrow بلا holder واضح | يُوثَّق السلوك |
| H2 | holder يُعاد تعيينه | يُوثَّق السلوك |
| H3 | holder يخرج من scope | يُوثَّق السلوك |
| H4 | nested scopes | يُوثَّق السلوك |
| H5 | عدة holders لنفس المتغير | يُوثَّق السلوك |
| H6 | borrow داخل شرط/loop | يُوثَّق السلوك |
| P1..P9 | الـ 9 probes كاملة | حسب جدول §2 |

### Baseline المعتمدة (مُثبَّتة قبل أي تعديل كود — 2026-08-10)

| المجموعة | النتيجة |
|----------|---------|
| `cargo test --lib ownership` | **118 passed / 0 failed** |
| `cargo test --test ownership_r3b` | **15 passed / 0 failed / 1 ignored** (T15 ⏭️ مؤجَّل إلى B.4) |
| `cargo test --test ownership_concurrency` | **26 passed / 2 failed** |
| المعروف الفاشلان | `concurrency_data_race_prevention_two_mutable` (F-OWN-001) + `concurrency_return_send` (F-OWN-002) — **خارج نطاق R3-B**، مسار RFC/bugfix مستقل |

---

## 7. نطاق خارجي (Out of Scope)

- لا Region Inference / NLL كامل / universal regions / Polonius.
- لا two-phase borrows.
- لا تغيير على `places_conflict` نفسها (تُؤخذ كما هي، وتُكمل لاحقًا عند الحاجة للحالات الناقصة).
- لا Send/Sync (مسار مستقل، ليس سببًا لـ return_send).
- إصلاحات F-OWN-001 (parser `&م`) و F-OWN-002 (return traversal) **مستقلة** عن R3-B وتُدار
  في مسار RFC/bugfix منفصل — لا تُلمس هنا.

---

## 8. المخاطر (Risks)

| الخطر | التخفيف |
|-------|---------|
| إدخال liveness قبل Place lowering | ترتيب المراحل إلزامي: B.1 قبل B.3/B.4 |
| `max(last_use, last_use)` غير مكافئ لـ NLL في بنى تحكم | اختبارات H1–H6 تحدد؛ تُسجَّل الانحرافات في R3-B.6 |
| مسار ownership ثانٍ عبر الـ API القديم | D7: القديم compatibility layer مؤقت → wrapper → إزالة |
| كسر اختبارات قائمة | كل مرحلة بوابة مستقلة + regression في R3-B.5 |
| `is_borrowed` يُستخدم كحقيقة ثانية | D1: يُشتق فقط، لا يُخزَّن؛ أي تعديل مباشر = انتهاك |

---

## 9. قرارات الـ Architect (سجل الاعتماد)

| القرار | النتيجة |
|--------|---------|
| Q1 liveness | ✅ اعتمد (line+column) **خلف `Location` abstract** — `is_borrow_live_at()` الدالة الوحيدة للمقارنة |
| Q2 `is_borrowed: bool` | ✅ إزالة كـ state — helper مشتق فقط؛ لا مصدرا حقيقة |
| Q3 RFC في الـ repo | ✅ موافق وبقوة — تُثبَّت في `docs/compiler/` |
| Q4 API الجديد | ✅ مؤقتًا compatibility layer فقط — لا مسار ثانٍ؛ ثم wrapper → deprecated → إزالة |
| ترتيب المراحل | **R3-B.1 → B.2 → B.3 → B.4 → B.5 → B.6** — لا نبدأ بـ access_place قبل Place lowering |
| Validation vs transition | **الكتابة لا تقتل الاستعارة**: حية = ERROR؛ ميتة = مسموح + cleanup |
| `borrow_set` | INSPIRE/ADAPT |
| `places_conflict` | TAKE |
| `kill_borrows_on_place` | TAKE |
| `region inference` | DEFER |
| `two-phase borrows` | DEFER |
| `Polonius` | REJECT |
| baseline | **لا يُلمس الكود قبل تثبيت baseline للاختبارات** (P1..P9 الحالية تُسجَّل قبل أي تعديل) |

---

## المراجع

- `src/ownership.rs` — الـ engine: Place/places_conflict/borrow_*/can_* (F1–F9)
- `src/ownership_pass.rs` — الـ pass: visit_reference_expression / visit_identifier / ref_holders (F5/F8/F10)
- `src/ownership_context.rs` — طبقة الـ context: error / variables / end_borrows_at_last_use
- Rust 1.94.1 `compiler/rustc_borrowck/src/borrow_set.rs` — BorrowSet/BorrowData (Location-keyed)
- Rust 1.94.1 `compiler/rustc_borrowck/src/places_conflict.rs` — places_conflict/projection conflict
- Rust 1.94.1 `compiler/rustc_borrowck/src/dataflow.rs:446-508` — kill_loans_out_of_scope vs kill_borrows_on_place
- Probes التجريبية (خارج الـ repo): `C:\Users\user\AppData\Local\Temp\opencode\own_probe` — النتائج 9/9 في §2
