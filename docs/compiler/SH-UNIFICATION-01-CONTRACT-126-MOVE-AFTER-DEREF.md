# عقد تنفيذي — #126: فجوة قبول الاستخدام بعد النقل عبر مرجع (Move-After-Deref)

**رقم العقد:** SH-UNIFICATION-01-CONTRACT-126  
**التاريخ:** 2026-11-06  
**الحالة:** `DRAFT — AWAITING REVIEW` (لا تصريح تنفيذ)  
**العيوب المرتبطة:** #126، #124 (سابق)، #88  
**القرارات الحاكمة:** D-3 (مُعتمد)، D-6 (مُعتمد)، D-8 (مُعتمد)

> **قاعدة العقد:** هذا المستند **لا يعدّل** `src/` ولا `tests/`. هو مواصفة قابلة للتنفيذ تُقدَّم للمراجعة قبل منح تصريح.

---

## 1. المشكلة المقيسة

### 1.1 الشاهد

```shahin
هيكل حاوية {
    عنصر: عدد,
}

دالة رئيسية() -> عدد {
    متغير ه = حاوية { عنصر: 42 }
    متغير ن = ه.عنصر        // نقل الحقل
    متغير ص = &ه.عنصر       // مرجع إلى الحقل المنقول
    أرجع *ص + 1             // استخدام بعد النقل
}
```

### 1.2 السلوك الحالي

| الطبقة | Arena | Legacy |
|--------|-------|--------|
| التحليل الدلالي | `verdict=accept` | `verdict=accept` |
| المشي (walk) | `verdict=accept diags=0` | لا يوجد walk مستقل |
| الخفض (lowering) | **قبول** → MIR → LLVM IR | **قبول** → MIR → LLVM IR |
| البوابة (gate) | `moves_classified=1`، لا UAM | لا حكم |
| التشغيل | crash / UB | crash / UB |

**الخلاصة المقيسة:** **لا مسار يرفض**. الفجوة ليست في مسار واحد — هي في **غياب الحقيقة** (fact) عن النقل عبر الحقل، وفي **غياب الموضع** (position) الذي يمكن الإعلان عنه.

### 1.3 ما أصلحه #124 ولم يُصلحه

| الحالة | #124 | #126 |
|--------|------|------|
| `(*م) = (*م) + 1` (نفس المحلي) | ✅ مُصلح (backward liveness) | — |
| `ه.عنصر` منقول ثم `&ه.عنصر` | ❌ | **هذا العيب** |
| `ه.عناصر[0]` منقول ثم استخدام | ❌ | **هذا العيب** (D-8 memo) |

---

## 2. الحكم المعماري المطبَّق

| القرار | الحكم | التطبيق على #126 |
|--------|-------|-------------------|
| **D-3** | مواقع مصدر حقيقية | التشخيص يحمل `(line, column)` من `SpanTable` — **شرط مسبق للقياس** |
| **D-6** | `OwnershipForward` = terminal authority | الحكم يصدر من البوابة، لا من lowering |
| **D-8** | lowering يجمع الحقائق ولا يحكم | lowering يُنتج `MoveFact` + `DerefUseFact`، لا verdict |

**قيد من مذكرة D-8:** «شرط أي خيار يملك حكم العنصر هو وجود **موضع عنصري** `[Field(عناصر), Index(_)]` في الـMIR المخدوم».  
⇒ **#126 لا يُنفَّذ قبل أن يوجد الموضع في MIR.** هذا شرط بنيوي، لا تفضيل.

---

## 3. توزيع المسؤوليات

```
┌──────────────────────────────────────────────────────────────────┐
│ 1. SemanticArena                                                 │
│    يُنتج: ArenaTypeKind::Ref(inner, mutable) + field types       │
└────────────────────────────┬─────────────────────────────────────┘
                             ▼
┌──────────────────────────────────────────────────────────────────┐
│ 2. Lowering                                                      │
│    يُنتج: MirMoveRecord { place: ه.عنصر, ... }                   │
│    يُنتج: DerefUseFact { ptr_place, referent_place, span }       │
│    ❌ لا يُصدر verdict                                           │
└────────────────────────────┬─────────────────────────────────────┘
                             ▼
┌──────────────────────────────────────────────────────────────────┐
│ 3. OwnershipForward::evaluate  ← السلطة النهائية (D-6)           │
│    يقرأ: MirMoveRecord + DerefUseFact + spans                    │
│    يُصدر: GateVerdict::Reject + OGA-DEREF-USE-AFTER-MOVE         │
└──────────────────────────────────────────────────────────────────┘
```

---

## 4. الملفات المتأثرة

| الملف | التغيير المطلوب | النوع |
|-------|------------------|-------|
| `src/mir.rs` | إضافة `DerefUseFact` struct + حقل في `MirFunction` | Data model |
| `src/arena_to_mir.rs` | إنتاج `DerefUseFact` عند كل `*س` (load) | Fact producer |
| `src/ast_to_mir.rs` | نفس المعالجة للمسار القديم | Fact producer |
| `src/ownership_gate.rs` | إضافة `evaluate_deref_use` + `OGA-DEREF-USE-AFTER-MOVE` | Verdict authority |
| `src/ownership_gate.rs` | إضافة `deref_use_checked` إلى `GateReport` | Metrics |
| `src/main.rs` | تمرير الحقائق إلى `OwnershipInput` | Wiring |
| `tests/` | اختبارات القبول + منع التراجع (§7) | Tests |

**شرط مسبق (blocker):** وجود موضع `[Field(..), Index(_)]` في MIR.  
**الحالة الحالية (مقيسة في D-8 memo):** `n_Index_proj=0` على المسارين ⇒ **الشرط غير محقق**.  
⇒ **#126 لا يبدأ تنفيذه قبل إغلاق فجوة الموضع العنصري** (وهي قدرة، لا حكم).

---

## 5. مواصفة الحقيقة (Fact) الجديدة

### 5.1 التعريف

```rust
// src/mir.rs
/// A dereference USE (`*س` in an rvalue position), recorded as a FACT by
/// lowering. Whether the referent was moved out earlier is a GATE question
/// (D-6/D-8), never a lowering question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerefUseFact {
    /// The place of the pointer local (`س` in `*س`).
    pub ptr_place: Place,
    /// The place the pointer refers to, when nameable (`ه.عنصر`).
    /// `None` when the pointer's target cannot be named — the gate then
    /// reports `Unavailable`, never `Accept`.
    pub referent_place: Option<Place>,
    /// Source span of the deref expression (real byte offsets).
    pub span: SpanId,
    /// MIR location of the load instruction.
    pub location: Location,
}
```

### 5.2 الإنتاج في lowering

```rust
// src/arena_to_mir.rs — عند خفض `*س` في موضع قراءة
mir.deref_use_facts.push(DerefUseFact {
    ptr_place: ptr_place.clone(),
    referent_place: self.borrow_target_place(arena, ptr_node).map(|(p, _)| p),
    span: /* span of the deref node */,
    location: Location { block, statement },
});
```

**ملاحظة:** `referent_place: None` **ليس** قبولاً — هو `Unavailable` في البوابة.

---

## 6. مواصفة الحكم (Verdict) في البوابة

### 6.1 الرمز الجديد

```rust
// src/ownership_gate.rs
pub const OGA_DEREF_USE_AFTER_MOVE: &str = "OGA-DEREF-USE-AFTER-MOVE";
```

### 6.2 الدالة

```rust
fn evaluate_deref_use(
    &self,
    mir_functions: &[MirFunction],
    canonical_move: &CanonicalMoveTable,
) -> DerefUseOutcome {
    let mut checked = 0usize;
    let mut violations = 0usize;
    let mut unavailable = 0usize;
    let mut diagnostics = Vec::new();

    for func in mir_functions {
        // Build the set of moved places (from carrier records).
        let moved: HashSet<&Place> = func.move_records.iter().map(|r| &r.place).collect();

        for fact in &func.deref_use_facts {
            checked += 1;
            let Some(referent) = &fact.referent_place else {
                unavailable += 1;
                diagnostics.push(GateDiagnostic {
                    code: OGA_DEREF_USE_AFTER_MOVE.to_string(),
                    message: "لا يمكن تسمية موضع المُشار إليه؛ الحكم غير متاح".into(),
                    location: self.span_location(fact.span),
                    provenance: None,
                });
                continue;
            };
            if moved.contains(referent) {
                violations += 1;
                diagnostics.push(GateDiagnostic {
                    code: OGA_DEREF_USE_AFTER_MOVE.to_string(),
                    message: format!(
                        "استخدام `*` لموضع نُقلت قيمته (`{:?}`) — use-after-move", referent
                    ),
                    location: self.span_location(fact.span),
                    provenance: None,
                });
            }
        }
    }

    DerefUseOutcome {
        verdict: if violations > 0 {
            ObligationStatus::Failed
        } else if unavailable > 0 {
            ObligationStatus::Unavailable
        } else {
            ObligationStatus::Satisfied
        },
        checked,
        violations,
        unavailable,
        diagnostics,
    }
}
```

### 6.3 الدمج في `evaluate`

```rust
let deref_use = self.evaluate_deref_use(mir_functions, canonical_move);
if deref_use.verdict == ObligationStatus::Failed {
    overall = GateVerdict::Reject;
}
// GateReport:
deref_use_checked: deref_use.checked,
deref_use_violations: deref_use.violations,
```

---

## 7. اختبارات القبول ومنع التراجع

### 7.1 اختبارات القبول

| # | الشاهد | المسار | المتوقع |
|---|--------|--------|---------|
| A1 | `ه.عنصر` منقول ثم `&ه.عنصر` ثم `*ص` | Arena | `Reject` + `OGA-DEREF-USE-AFTER-MOVE` |
| A2 | نفس الشاهد | Legacy | `Reject` + نفس الرمز |
| A3 | `ه.عنصر` منقول ثم `*ص` حيث `ص` لم يُنشأ من الحقل | Arena | `Accept` (لا نقل للموضع) |
| A4 | `*ص` حيث `ص` لم يُنشأ من موضع منقول | Arena | `Accept` |
| A5 | `*ص` حيث `ص` مؤشر غير قابل للتسمية | Arena | `Unavailable` (لا `Accept`) |
| A6 | موضع التشخيص | كلاهما | `(line, column)` حقيقي — **D-3 شرط** |

### 7.2 اختبارات منع التراجع

| # | الشاهد | الغرض |
|---|--------|-------|
| R1 | `compiler/combined_self_host.sha` | G2 = 136/10/0 |
| R2 | `compiler/combined.sha` | G3 = 145/1 |
| R3 | `tests/arena_deref_pointee_codegen.rs` | لا تراجع في deref سليم |
| R4 | `tests/ao_arena_ref_reuse_liveness.rs` | لا تراجع في #124 |
| R5 | `tests/arena_nll_borrow_conflict.rs` | لا تراجع في NLL |

### 7.3 اختبار التكافؤ

```rust
#[test]
fn move_after_deref_verdict_identical_across_routes() {
    let src = include_str!("fixtures/w_moved_deref.sha");
    let arena = run_route(src, Route::Arena);
    let legacy = run_route(src, Route::Legacy);
    assert_eq!(arena.verdict, GateVerdict::Reject);
    assert_eq!(legacy.verdict, GateVerdict::Reject);
    assert_eq!(arena.diagnostic_code, legacy.diagnostic_code);
    assert_eq!(arena.location, legacy.location);
}
```

---

## 8. ترتيب التنفيذ داخل #126 (إلزامي)

```
الخطوة 0 (BLOCKER): إغلاق فجوة الموضع العنصري [Field, Index] في MIR
                    — بدونها لا يوجد ما يُعرَض على الحاكم (D-8 memo §5)
الخطوة 1: إضافة DerefUseFact إلى src/mir.rs
الخطوة 2: إنتاج DerefUseFact في lowering (المسارين)
الخطوة 3: إضافة evaluate_deref_use + الرمز إلى البوابة
الخطوة 4: قياس: هل البوابة ترفض الشاهد؟ (يجب أن ترفض)
الخطوة 5: تشغيل اختبارات منع التراجع
الخطوة 6: قياس G2/G3
```

**لماذا الخطوة 0 أولاً؟** لأن مذكرة D-8 أثبتت بالقياس أن `n_Index_proj=0` على المسارين — أي أن الموضع العنصري **غير موجود** في MIR. إضافة حكم على موضع غير موجود = ادعاء بلا مُعرَض.

---

## 9. المخاطر والقيود

| المخاطرة | التخفيف |
|----------|---------|
| `referent_place: None` قد يُفسَّر قبولاً | البوابة تُصدر `Unavailable` صراحةً |
| `moved.contains(referent)` قد يُخطئ في الحقول المتداخلة | مقارنة `Place` كاملة (local + projection) |
| فجوة الموضع العنصري قد تكون واسعة | تُعالَج كعيب قدرة منفصل، لا تُدمج في #126 |
| Legacy قد لا يُنتج `move_records` للحقول | مراجعة `ast_to_mir.rs` — مذكرة D-8 §5 تُثبت أن Legacy لا يسجّل نقل الحقل |

**قيد من مذكرة D-8:** «Legacy يقبل ويخدم. الجذر أن خافض Legacy يخفض قراءة الحقل بـ`object: Copy` لا `Move`، ولا سجّل `MirMoveRecord` لنقل الحقل».  
⇒ **#126 يتطلب إصلاح إنتاج الحقائق في Legacy أيضاً**، لا البوابة فقط.

---

## 10. معايير الإغلاق

- [ ] الخطوة 0 مُغلقة (موضع `[Field, Index]` موجود في MIR)
- [ ] `DerefUseFact` موجود في `src/mir.rs`
- [ ] lowering يُنتج `DerefUseFact` على المسارين
- [ ] Legacy يُنتج `MirMoveRecord` لنقل الحقل (إصلاح جذر D-8 §5)
- [ ] `OGA-DEREF-USE-AFTER-MOVE` موجود في البوابة
- [ ] A1–A6 خضراء
- [ ] R1–R5 خضراء (G2=136/10/0، G3=145/1)
- [ ] تقرير قياس قبل/بعد موثّق

---

## 11. ما لا يشمله هذا العقد

- ❌ إصلاح #133 (shared-ref write) — عقد منفصل
- ❌ إصلاح #134/#125 (layout swallow) — عقد منفصل
- ❌ إغلاق فجوة الموضع العنصري (الخطوة 0) — عيب قدرة منفصل
- ❌ تغيير المسار الافتراضي
- ❌ تعديل `compiler/combined_self_host.sha`

---

**الحالة:** `DRAFT — AWAITING REVIEW`  
**التصريح المطلوب:** مراجعة المالك + تصريح تنفيذ مستقل  
**المرجع:** [`SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md`](SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md) §0، [`D-8-EVIDENCE-MEMO.md`](D-8-EVIDENCE-MEMO.md)
