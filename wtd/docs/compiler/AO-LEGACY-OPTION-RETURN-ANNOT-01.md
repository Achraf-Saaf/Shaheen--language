# AO-LEGACY-OPTION-RETURN-ANNOT-01 — `خيار<T>` / `نتيجه<T, E>` في تخفيض MIR تُقرأ `Unknown` فترفض البوابة برنامجاً قانونياً

**الحالة:** **مغلق بالقياس 2026-11-09** لإصلاح النوع/الحكم. العيب الأعمق الذي كشفه (بناء قيم `بعض`/`لا_شيء`/`نجاح`/`فشل` في تخفيض legacy) **أُسدّ لاحقاً في نفس اليوم** (DEBT-E2E-08 / AO-LEGACY-ENUM-CTOR-ZERO-01): البانيات تُخفض الآن إلى المجمّع الموسوم القانوني، والكابستونات الخمسة تعمل على المسار الافتراضي أيضاً، ورُقّيت إلى `SMOKE_CELLS` (انظر §5 الملحق أدناه).
**النطاق:** تخفيض MIR للمسار الافتراضي (`src/ast_to_mir.rs`). الساحة سليمة (`--arena` يقبل ويشغّل الكابستونات الخمسة).

---

## 1. الشواهد

| الشاهد | قبل | بعد |
|---|---|---|
| `tests/m1_capstones/capstone1_opt_some_30.sha` (legacy) | `[OWNERSHIP GATE] REJECT` — `OGA-DROP-MISSING-DROP: local 0 (type id 11, registered is_drop) is dropped NOWHERE and moved NOWHERE` | `[GATE-REPORT] verdict=Accept` |
| `tests/m1_capstones/capstone_e19_06_full.sha` (legacy) | نفس الرفض على `local 0` و`local 6` (نوعا `خيار<عدد>` و`نتيجه<عدد, نص>`) | `verdict=Accept` |

الثنائي: `target/debug/shahin.exe`، sha256 `c38927ca…` (2026-11-09 10:55 UTC).

## 2. السبب الجذري — مصدرا حقيقة لنوع الإرجاع

للمسار الافتراضي محللان للنوع:

1. **المحلل الدلالي** (`semantic/mod.rs::string_to_type`) — يعرف `اختياري<T>`، و`خيار<T>` (مع حارس «لا وجود لهيكل/تعداد مسجّل بالاسم»، `AO-LEGACY-OPTION-ANNOT-ALIAS-01`)، و`نتيجه<T,E>`. سجلّه المقاس: `ابحث_عمر -> Optional(Number)`.
2. **مخفض MIR** (`ast_to_mir.rs::resolve_type_identifier`) — محلل مستقل يعرف الأوليات والمراجع والمؤشرات والمصفوفات والهياكل، لكن **لا يعرف عائلة `خيار`/`نتيجه`**: فرع النوع العام يعيد نوع القاعدة، و`خيار` غير مسجّل فيعود `Unknown`.

`resolve_type_identifier` كان **يتقدّم** على السجل في موضعين (التسجيل المسبق ~892، و`lower_function` ~2656)، فيصير:

- `mir.return_type` للدالة `TypeId(11) = Unknown`،
- و`return_type` لكل نداء إلى دالتها `TypeId(11)`،
- وجدول الخصائص يسجّل `Unknown` بـ`is_drop = true`.

النتيجة: خانة نداء تحمل مالك إسقاط لا يُسقط ولا يُنقل — رفض طرفي على برنامج لا يملك أي مورد قابل للإسقاط (`خيار<عدد>` هو `Copy`: `copy=true drop=false`، `TypeId(17)`).

## 3. الإصلاح

دالة صغيرة `prefer_resolved_return_type(resolved, name)`:

- إن كان ما حلّه المخفض **ملموساً** → يُحترم كما هو (لا تغيير لسلوك أي تعليق ملموس).
- إن كان `Unknown` **وسجل المحلل يعرف نوعاً ملموساً** → يُؤخذ نوع السجل.
- إن كان الاثنان غير معروفين → يبقى `Unknown` القديم (لا اختراع).

طُبِّق في الموضعين. النتيجة المقاسة: `return_type` للنداء صار `TypeId(17)`، و`Optional(Number)` في MIR.

## 4. الشاهد الجديد

`tests/ao_legacy_option_return_annot.rs` — خليتان:

1. `option_return_annotation_is_not_unknown_in_legacy_lowering`: `-> خيار<عدد>` ⟹ `Optional(Number)` + حكم البوابة `Accept`.
2. `result_return_annotation_is_not_unknown_in_legacy_lowering`: `-> نتيجه<عدد, نص>` ⟹ `Generic("نتيجة", [Number, Str])` + حكم البوابة `Accept`.

## 5. ما كشفه الإصلاح — وقُيِّد ولم يُخفَ

بعد قبول البوابة صار الكابستان يصلان إلى المولد، ففشلا في `llc`:

```
error: invalid cast opcode for cast from 'i64' to '{ i64, i1 }'
  %6 = bitcast i64 0 to { i64, i1 }
```

التفريغ يبيّن السبب: `ارجع بعض(30)` و`ارجع لا_شيء` و`ارجع نجاح(...)`/`فشل(...)` تُخفض كلها إلى

```
Return { value: Some(Constant(TypeId(0=Number), Int(0))) }
```

أي أن **بناء قيم خيار/نتيجة غير منفّذ أصلاً** في تخفيض legacy (`SomeExpression`/`NoneExpression` بلا فرع، فتسقط على مسار الصفر الصامت — نفس عائلة #135/AO-ARENA-BORROW-SILENT-NULL-01).

**لم يُصلَح هنا** لأنه قدرة تخفيض كاملة (بناء مجمّع + تدمير مطابقة + إسقاط) وليست تصحيح ملكية؛ توسيعها داخل شريحة الملكية يخالف قيد «لا توسّع المهمة». سُجّل:

- `DEBT-E2E-08-LEGACY-ENUM-CTOR` في سجل `tests/e2e_execution_sweep.rs` بسَطرَين مثبّتين على الصنف المقاس `CODEGEN-LLC` (لا `PRE-GATE`)، وبتعليق يشرح لماذا تغيّر الصنف. (الرقم 08 لأن 01–07 مشغولة في `AO-E2E-SWEEP-01.md`.)
- `AO-LEGACY-ENUM-CTOR-ZERO-01` كاسم للعيب الأعمق.
- خلية الأداة `e2e_instrument_sees_its_own_failure_modes` صارت تشهد صنف `CODEGEN-LLC` بهذا الكابستون (بدل `PRE-GATE`، الذي ما زال مشهوداً بـ`parse_error.sha`).

**لا ابتلاع:** السطران ما زالا أحمرين (الكابستون لا يُبنى ولا ينفّذ على legacy)، والاختبار يفشل تلقائياً إن تغيّر الصنف مرة أخرى.

## 6. الأدلة بعد الإصلاح

| القياس | النتيجة |
|---|---|
| `cargo test --test ao_legacy_option_return_annot` | 2/2 |
| `cargo test --test e2e_execution_sweep` | 7 passed / 0 failed / 3 ignored (بالـpins المعدّلة) |
| G2 (`--compare`، 146 برنامجاً) | **137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 UNPARSED** — الجدول **مطابق بايتاً ببايت** لجدول ما قبل الشريحة (`verdict3_pre_slice167.tsv`، `cmp` فارغ) بعد إعادة قياس نظيفة 2026-11-09 12:03 |
| تصحيح أداة G2 | الجدول الأول (11:52) كان **مختلطاً**: سحب بدأ قبل اكتمال بناء الثنائي فقرأ ثلاث صفوف مبكرة بالثنائي القديم (`lexer 247/113` بدل `245/111`، `ast_printer 35/7` بدل `33/5`، `ast_validator 46/15` بدل `43/12`). أعيد السحب كاملاً بعد البناء النهائي فطابقت الصفوف الأساس. لا يُنشر جدول سحب بُني أثناء استبدال الثنائي |
| `--arena` كابستون1 | `verdict=Accept` كما قبل الإصلاح |

## 7. البقايا

- ~~AO-LEGACY-ENUM-CTOR-ZERO-01 (بناء القيم)~~ — **أُسدّ 2026-11-09 لاحقاً** (ملحق A أدناه).
- `--compare` لا يشغّل هذه الشريحة (G2 ثابت قبل/بعد)، فحارس الانحدار الحقيقي هو الخليتان الجديدتان + e2e.

## ملحق A — سدّ DEBT-E2E-08 (2026-11-09، الثنائي `c1ae4ccd…`)

البانيات `بعض`/`لا_شيء`/`نجاح`/`فشل` تُخفض الآن عبر `lower_builtin_option_ctor` / `lower_builtin_result_ctor` (`src/ast_to_mir.rs:8010` / `:8108`) إلى المجمّع الموسوم القانوني بدل الثابت 0، مع مواضع الاستضافة الثلاث (تهيئة، حقل هيكل، إسناد) و`اذا دع` (`AO-LEGACY-OPTION-CTOR-IFLET-01`).

القياس على المسار الافتراضي: الكابستونات الخمسة `CLEAN-RUN` بمخرجات `30` / `-2` / `25` / `-4` / `30,-2,25,-4` مطابقةً للذهبيات الملتزمة (`tests/e2e/golden/capstone*.txt` موجودة منذ لقطة الأساس 2026-11-03). الترقية المنفّذة:

- حُذف صفّا السجل المثبّتان (`capstone1_opt_some_30`، `capstone_e19_06_full`) من `e2e_pinned_defects_still_reproduce` — السجل الآن فارغ والآلية باقية.
- أُضيفت الكابستونات الخمسة إلى `SMOKE_CELLS` (مساران + ذهبيات) — معيار قبول **أعلى** من التثبيت السابق.
- شاهد صنف `CODEGEN-LLC` في خلية الأداة أُعيد تثبيتُه على `compiler/combined.sha` (legacy، `AO-LEGACY-BOOL-MIXED-WIDTH-01`، صف G3 الوحيد MISMATCH) — شاهد حيّ مقاس (9s، `'%19' defined with type 'i1' but expected 'i64'`)، لا حذف للفحص.
- المرآة `e2e_defect_promotion_check` تعمل وتنجح (1/1) بعد تحديث توقّع legacy من `PRE-GATE` القديم إلى السلوك الصحيح.

`cargo test --test e2e_execution_sweep`: **7/0/3**. شاهد `اذا دع` (`bind_opt.sha`) يطبع «أهلاً» على المسارين.
