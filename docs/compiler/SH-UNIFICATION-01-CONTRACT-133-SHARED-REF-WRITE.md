# عقد تنفيذي — #133: حكم الكتابة عبر مرجع مشترك (Shared-Reference Write Verdict)

**رقم العقد:** SH-UNIFICATION-01-CONTRACT-133  
**التاريخ:** 2026-11-06  
**الحالة:** `DRAFT — AWAITING REVIEW` (لا تصريح تنفيذ)  
**العيوب المرتبطة:** #133، #88  
**القرارات الحاكمة:** D-6 (مُعتمد)، D-8 (مُعتمد)، D-3 (مُعتمد)

> **قاعدة العقد:** هذا المستند **لا يعدّل** `src/` ولا `tests/`. هو مواصفة قابلة للتنفيذ تُقدَّم للمراجعة قبل منح تصريح.

---

## 1. المشكلة المقيسة

### 1.1 الشاهد

```shahin
دالة عدّل(س: &عدد) {
    *س = 9
}

دالة رئيسية() -> عدد {
    متغير ج = 5
    عدّل(&ج)
    أرجع ج
}
```

### 1.2 السلوك الحالي (مقيس 2026-11-06)

| الطبقة | Arena | Legacy |
|--------|-------|--------|
| التحليل الدلالي | `verdict=accept` | `verdict=accept` |
| المشي (walk) | `verdict=accept diags=0` | لا يوجد walk مستقل |
| الخفض (lowering) | **رفض**: `AO-ARENA-REF-STORE-NEEDS-MUTABLE-01` | **قبول** + `rc=2` (segfault/abort) |
| البوابة (gate) | لا تصل — الرفض قبلها | لا تصل — لا حكم |
| التشغيل | لا مخرج | `rc=2` |

**الخلاصة المقيسة:** الحكم اليوم **خفضي** (lowering-era)، وليس حكم ملكية. المساران **يختلفان** في النتيجة، وكلاهما لا يُصدر حكماً ملكياً صحيحاً.

### 1.3 موقع الكود الحالي

`src/arena_to_mir.rs:5255-5261` (موضع لحظة الصياغة؛ بعد تنفيذ CONTRACT-134/133 أصبح النص الحاكم عند `:5312` — مقاس 2026-11-07):
```rust
if !is_mut || is_raw_pointer {
    self.lower_errors.push(format!(
        "AO-ARENA-REF-STORE-NEEDS-MUTABLE-01: الكتابة عبر مرجع تتطلب مرجعاً متحركاً عند العقدة {}؛ المرجع المشترك أو المؤشر الخام مرفوض",
        ptr_node.0
    ));
    return (Operand::Constant(self.number_type(), Constant::Int(0)), block);
}
```

**التصنيف الحالي (مكتوب في التعليق نفسه، سطر 5195):** «a capability gap (#88 / decision D-8), not a verdict».

---

## 2. الحكم المعماري المطبَّق

| القرار | الحكم | التطبيق على #133 |
|--------|-------|-------------------|
| **D-6** | `OwnershipForward` = terminal authority | الحكم النهائي يجب أن يصدر من `OwnershipForward::evaluate` |
| **D-8** | lowering يجمع الحقائق ولا يحكم | `arena_to_mir.rs` يجب أن **يُنتج حقيقة** (fact) لا **حكماً** (verdict) |
| **D-3** | مواقع مصدر حقيقية | التشخيص النهائي يحمل `(line, column)` من `SpanTable`، لا `NodeId` |

---

## 3. توزيع المسؤوليات (Fact Producer vs Verdict Authority)

```
┌──────────────────────────────────────────────────────────────────┐
│ 1. Lexer/Parser                                                  │
│    يُنتج: AST + spans حقيقية                                     │
└────────────────────────────┬─────────────────────────────────────┘
                             ▼
┌──────────────────────────────────────────────────────────────────┐
│ 2. SemanticArena                                                 │
│    يُنتج: ArenaTypeKind::Ref(inner, mutable) لكل معامل مرجع      │
│    ← هذا هو مصدر الحقيقة عن "هل المرجع متحرك؟"                   │
└────────────────────────────┬─────────────────────────────────────┘
                             ▼
┌──────────────────────────────────────────────────────────────────┐
│ 3. Lowering (arena_to_mir.rs / ast_to_mir.rs)                    │
│    يُنتج: MIR + MirMoveRecord + BorrowFact                       │
│    ❌ لا يُصدر verdict ملكي                                      │
│    ✅ يُصدر: DerefStoreFact { ptr_place, referent_ty, is_mut }   │
└────────────────────────────┬─────────────────────────────────────┘
                             ▼
┌──────────────────────────────────────────────────────────────────┐
│ 4. OwnershipForward::evaluate  ← السلطة النهائية (D-6)           │
│    يقرأ: DerefStoreFact + type_props + spans                     │
│    يُصدر: GateVerdict::Reject + GateDiagnostic                   │
│    الرمز: OGA-DEREF-STORE-SHARED-REF (جديد)                      │
└──────────────────────────────────────────────────────────────────┘
```

---

## 4. الملفات المتأثرة

| الملف | التغيير المطلوب | النوع |
|-------|------------------|-------|
| `src/arena_to_mir.rs` | إزالة `lower_errors.push` لـ `AO-ARENA-REF-STORE-NEEDS-MUTABLE-01`؛ إنتاج `DerefStoreFact` بدلاً منه | Fact producer |
| `src/ast_to_mir.rs` | نفس المعالجة للمسار القديم (إن كان يُصدر حكماً مماثلاً) | Fact producer |
| `src/mir.rs` | إضافة `DerefStoreFact` struct + حقل في `MirFunction` | Data model |
| `src/ownership_gate.rs` | إضافة `evaluate_deref_store` + رمز `OGA-DEREF-STORE-SHARED-REF` | Verdict authority |
| `src/ownership_gate.rs` | إضافة `deref_store_checked` إلى `GateReport` | Metrics |
| `src/main.rs` | تمرير `DerefStoreFact` إلى `OwnershipInput` | Wiring |
| `tests/` | اختبارات القبول + منع التراجع (انظر §7) | Tests |

**ملفات لا تُلمس في هذه المرحلة:**
- `src/nll.rs` (لا علاقة)
- `src/parser.rs` (لا علاقة — هذا عيب ملكية لا نحوي)
- `compiler/combined_self_host.sha` (لا علاقة)

---

## 5. مواصفة الحقيقة (Fact) الجديدة

### 5.1 التعريف

```rust
// src/mir.rs
/// A store through a reference (`*س = قيمة`), recorded as a FACT by lowering.
/// The verdict on whether the reference is mutable enough belongs to the gate
/// (D-6/D-8), never to the lowering stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerefStoreFact {
    /// The place of the pointer local (`س` in `*س = ...`).
    pub ptr_place: Place,
    /// The referent type as declared (`عدد` in `&عدد`).
    pub referent_ty: TypeId,
    /// Whether the reference was declared mutable (`&متحرك`).
    pub is_mut: bool,
    /// Whether the pointer is a raw pointer (`*T`), not a safe reference.
    pub is_raw_pointer: bool,
    /// Source span of the store expression (real byte offsets).
    pub span: SpanId,
    /// MIR location of the store instruction.
    pub location: Location,
}
```

### 5.2 الإنتاج في lowering

```rust
// src/arena_to_mir.rs — داخل lower_deref_store
// ❌ إزالة:
// if !is_mut || is_raw_pointer {
//     self.lower_errors.push(format!("AO-ARENA-REF-STORE-NEEDS-MUTABLE-01: ..."));
//     return (Operand::Constant(...), block);
// }

// ✅ إضافة:
mir.deref_store_facts.push(DerefStoreFact {
    ptr_place: ptr_place.clone(),
    referent_ty,
    is_mut,
    is_raw_pointer,
    span: /* span of ptr_node */,
    location: Location { block, statement: mir.blocks[block].instructions.len() },
});
```

**ملاحظة حرجة:** إزالة الرفض من lowering **لا تعني** أن البرنامج سيُقبل. البوابة سترفضه. لكن **الترتيب** مهم: يجب أن تُضاف البوابة **قبل** إزالة الرفض، وإلا فسيكون هناك نافذة قبول خاطئ.

---

## 6. مواصفة الحكم (Verdict) في البوابة

### 6.1 الرمز الجديد

```rust
// src/ownership_gate.rs
pub const OGA_DEREF_STORE_SHARED_REF: &str = "OGA-DEREF-STORE-SHARED-REF";
```

### 6.2 الدالة

```rust
fn evaluate_deref_store(&self, mir_functions: &[MirFunction]) -> DerefStoreOutcome {
    let mut checked = 0usize;
    let mut violations = 0usize;
    let mut diagnostics = Vec::new();

    for func in mir_functions {
        for fact in &func.deref_store_facts {
            checked += 1;
            if !fact.is_mut || fact.is_raw_pointer {
                violations += 1;
                let location = self.span_location(fact.span);
                diagnostics.push(GateDiagnostic {
                    code: OGA_DEREF_STORE_SHARED_REF.to_string(),
                    message: format!(
                        "الكتابة عبر {} تتطلب مرجعاً متحركاً (`&متحرك`)؛ {} مرفوض",
                        if fact.is_raw_pointer { "مؤشر خام" } else { "مرجع مشترك" },
                        if fact.is_raw_pointer { "المؤشر الخام" } else { "المرجع المشترك" }
                    ),
                    location,
                    provenance: None,
                });
            }
        }
    }

    DerefStoreOutcome {
        verdict: if violations > 0 { ObligationStatus::Failed } else { ObligationStatus::Satisfied },
        checked,
        violations,
        diagnostics,
    }
}
```

### 6.3 الدمج في `evaluate`

```rust
// src/ownership_gate.rs — داخل pub fn evaluate
let deref_store = self.evaluate_deref_store(mir_functions);
// ... في تجميع overall_verdict:
if deref_store.verdict == ObligationStatus::Failed {
    overall = GateVerdict::Reject;
}
// ... في GateReport:
deref_store_checked: deref_store.checked,
deref_store_violations: deref_store.violations,
```

---

## 7. اختبارات القبول ومنع التراجع

### 7.1 اختبارات القبول (Acceptance)

| # | الشاهد | المسار | المتوقع |
|---|--------|--------|---------|
| A1 | `*س = 9` حيث `س: &عدد` | Arena | `GateVerdict::Reject` + `OGA-DEREF-STORE-SHARED-REF` |
| A2 | `*س = 9` حيث `س: &عدد` | Legacy | `GateVerdict::Reject` + نفس الرمز |
| A3 | `*س = 9` حيث `س: &متحرك عدد` | Arena | `GateVerdict::Accept` |
| A4 | `*س = 9` حيث `س: &متحرك عدد` | Legacy | `GateVerdict::Accept` |
| A5 | `*س = 9` حيث `س: *عدد` (raw) | Arena | `Reject` + نفس الرمز |
| A6 | موضع التشخيص | كلاهما | `(line, column)` حقيقي من `SpanTable`، ليس `NodeId` |

### 7.2 اختبارات منع التراجع (Regression Guards)

| # | الشاهد | الغرض |
|---|--------|-------|
| R1 | `compiler/combined_self_host.sha` | G2 يبقى 136/10/0 |
| R2 | `compiler/combined.sha` | G3 يبقى 145/1 |
| R3 | `tests/arena_deref_store.rs` (موجود) | لا تراجع في الكتابة عبر `&متحرك` |
| R4 | `tests/ao_arena_ref_annotation.rs` (موجود) | لا تراجع في تحليل المراجع |
| R5 | `tests/ao_mir_borrow_region.rs` (موجود) | لا تراجع في مناطق الاقتراض |

### 7.3 اختبار التكافؤ بين المسارات

```rust
#[test]
fn shared_ref_write_verdict_identical_across_routes() {
    let src = "دالة عدّل(س: &عدد) { *س = 9 }\nدالة رئيسية() -> عدد { متغير ج = 5; عدّل(&ج); أرجع ج }";
    let arena = run_route(src, Route::Arena);
    let legacy = run_route(src, Route::Legacy);
    assert_eq!(arena.verdict, GateVerdict::Reject);
    assert_eq!(legacy.verdict, GateVerdict::Reject);
    assert_eq!(arena.diagnostic_code, legacy.diagnostic_code);
    assert_eq!(arena.location, legacy.location);
}
```

---

## 8. ترتيب التنفيذ داخل #133 (إلزامي)

```
الخطوة 1: إضافة DerefStoreFact إلى src/mir.rs (data model فقط)
الخطوة 2: إنتاج DerefStoreFact في lowering — مع الإبقاء على الرفض الحالي
الخطوة 3: إضافة evaluate_deref_store إلى البوابة + الرمز
الخطوة 4: قياس: هل البوابة ترفض الآن؟ (يجب أن ترفض)
الخطوة 5: إزالة الرفض من lowering (AO-ARENA-REF-STORE-NEEDS-MUTABLE-01)
الخطوة 6: قياس: هل السلوك لم يتغير؟ (يجب أن يبقى Reject)
الخطوة 7: تشغيل اختبارات منع التراجع
```

**لماذا هذا الترتيب؟** لأن إزالة الرفض قبل إضافة البوابة = نافذة قبول خاطئ (برنامج يكتب عبر مرجع مشترك ويُقبل).

---

## 9. المخاطر والقيود

| المخاطرة | التخفيف |
|----------|---------|
| إزالة الرفض من lowering قد تكشف حالات أخرى كانت محجوبة | قياس G2/G3 بعد الخطوة 5 |
| `DerefStoreFact` قد لا يُنتج في كل مسارات lowering | مراجعة `ast_to_mir.rs` أيضاً |
| البوابة قد لا تصل في بعض المسارات | التحقق من `main.rs` wiring |
| `AO-ARENA-REF-STORE-NEEDS-MUTABLE-01` مُشار إليه في اختبارات موجودة | تحديث `tests/arena_deref_store.rs:9970` |

**قيد صريح من المالك:** «لا نزيل الأحكام القديمة ولا نحوّل المسار الافتراضي قبل إثبات التكافؤ وتغطية الحالات.»  
⇒ الخطوة 5 لا تُنفَّذ إلا بعد أن تُثبت الخطوة 4 أن البوابة ترفض فعلاً.

---

## 10. معايير الإغلاق (Definition of Done)

- [ ] `DerefStoreFact` موجود في `src/mir.rs`
- [ ] lowering يُنتج `DerefStoreFact` على المسارين
- [ ] `OGA-DEREF-STORE-SHARED-REF` موجود في `src/ownership_gate.rs`
- [ ] `evaluate_deref_store` مُدمج في `evaluate`
- [ ] A1–A6 خضراء
- [ ] R1–R5 خضراء (G2=136/10/0، G3=145/1)
- [ ] `AO-ARENA-REF-STORE-NEEDS-MUTABLE-01` لم يعد يُصدر من lowering
- [ ] تقرير قياس قبل/بعد موثّق

---

## 11. ما لا يشمله هذا العقد

- ❌ إصلاح #126 (move-after-deref) — عقد منفصل
- ❌ إصلاح #134/#125 (layout swallow) — عقد منفصل
- ❌ تغيير المسار الافتراضي (arena vs legacy)
- ❌ إزالة `AO-ARENA-DEREF-STORE-NEEDS-DROP-01` (قدرة منفصلة، #88)
- ❌ تعديل `compiler/combined_self_host.sha`

---

**الحالة:** `DRAFT — AWAITING REVIEW`  
**التصريح المطلوب:** مراجعة المالك + تصريح تنفيذ مستقل  
**المرجع:** [`SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md`](SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md) §0
