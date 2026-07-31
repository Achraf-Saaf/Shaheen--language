# I9.2 Audit — Current Trait-Impl Selection Path

> Audit قبل تنفيذ Candidate Ranking — يوثق المسار الحالي لاختيار الـ impl، ويحدد نقطة الإدخال الصحيحة للـ Ranking.
> الهدف: ألا يتحول الـ Ranking إلى `if` متفرقة في أماكن مختلفة.

| الحقل | القيمة |
|--------|--------|
| **المرحلة** | I9.2 (Audit Step) |
| **التاريخ** | 2026-07-31 |
| **المرجع** | v0.6.0, `docs/compiler/specialization-candidate-ranking.md` |
| **الحالة** | ✅ مكتمل — النتائج تحدد خطة التنفيذ |

---

## 1. المسار الحالي (Current Selection Flow)

```
Generic trait-bound call: x.اسم()   (x: ت: قابل_للوصف)
│
├─ Lowering — arena_to_mir.rs:1365
│     يسجل MethodOrigin::TraitBound { typevar_id, trait_name, method_name }
│     (Call terminator يحمل مؤقتًا "قابل_للوصف@اسم")
│
├─ I8 Phase 5 (monomorphization work queue) — arena_to_mir.rs:927
│     لكل دالة مستنسخة: patch_trait_bound_calls(...)
│
├─ patch_trait_bound_calls — arena_to_mir.rs:1103
│  │
│  ├─ typevar_map[typevar_id] → ShahinType → concrete_name      (1117-1135)
│  │
│  ├─ resolve_trait_bound_call(...)  — arena_to_mir.rs:3013
│  │     = EXACT KEY LOOKUP — لا تكرار، لا جمع مرشحين:
│  │       registry[trait][concrete].methods.has(method) → return فورًا
│  │       (fallbacks: اختلافات تهجئة الاسم normal/un-normalized فقط)
│  │
│  ├─ Some(name)  → sanitize → dispatch إلى Struct#method        (1138-1142)
│  ├─ None ∧ default_trait_mirs[trait@method] موجود
│  │        → clone MIR الافتراضي → تسميته "concrete#method"    (1143-1150)
│  ├─ None ∧ لا default  → خطأ unresolved_trait_call            (1151-1155)
│  │
│  └─ patch لـ Call terminator → الاسم النهائي                  (1158-1166)
```

**القرار الحالي موزّع على مرحلتين:** `resolve_trait_bound_call` (lookup) ثم `patch_trait_bound_calls` (fallback/error). الـ Ranking سيتعين أن يكون **مرحلة واحدة** تحتوي الاثنين.

## 2. بنية الـ Registry (trait_checker.rs:23-24)

```rust
pub type TraitImplRegistry =
    HashMap<String, HashMap<String, (ImplOrigin, HashMap<String, (Vec<ShahinType>, ShahinType)>)>>;
//          trait    →  type     →  (origin, method → signature)
```

- **مدخل واحد فقط لكل (trait, type):** أي impl ثانٍ على نفس النوع → خطأ `تطبيق مكرر` (semantic_arena.rs:2661-2665).
- **التسجيل** — `visit_impl_declaration` (semantic_arena.rs:2640-2668): اسم النوع يُؤخذ كـ `Identifier` → نص. impl عام مثل `تطبيق X لـ ت` سيُسجل تحت النص الحرفي `"ت"` ولن يطابق أي نوع ملموس أبدًا — **لا توجد آلية مطابقة للـ generic impls أصلاً**.
- **الـ parser** — `parse_impl_trait_statement` (parser.rs:2517-2541): هدف الـ impl = `Identifier | Type` فقط. **لا قائمة معاملات عامة ولا bounds (`<>`/`:`) على الـ impl** → الـ generic blanket impls غير قابلة للتحليل حاليًا (يُعالج في I9.3 — RFC معتمد).

## 3. إجابات أسئلة الـ Audit

| السؤال | الإجابة |
|--------|---------|
| هل يحتفظ النظام بكل المرشحين؟ | **لا.** `resolve_trait_bound_call` lookup بمفتاح دقيق ويعيد أول (والوحيد) تطابق فورًا — لا يجمع أي قائمة مرشحين. |
| هل البنية الحالية قادرة على استيعاب عدة مرشحين؟ | **لا.** HashMap داخلي بمفتاح اسم النوع = مدخل واحد لكل (trait, type). التكرار يعتبر خطأ Coherence. |
| هل توجد Generic/Blanket impls؟ | **لا فعليًا.** لا تحليل في الـ parser (لا `<>` ولا bounds)، ولا تسجيل منفصل، ولا مطابقة. التسجيل الحالي يخزن الاسم الحرفي للمعامل العام فيصبح مدخلًا ميتًا. |
| أين يجب إدخال الـ Ranking؟ | في نقطة القرار الحالية نفسها (arena_to_mir.rs:1138-1156) — لكن كمصدر المرشحين: الـ Registry نفسه يحتاج إعادة هيكلة قبل أن يصبح "جمع مرشحين" ممكنًا. |

## 4. الاستنتاج المعماري

البنية الحالية هي **exact-lookup-first-match** — وهذا يصلح لـ I9.1 (concrete vs default) لكنه **لا يصلح لـ I9.2** كما توقعنا.

الحالة التي كانت شرطًا للتنفيذ المباشر — "أن يستطيع `trait_resolution.rs` جمع جميع المرشحين" — **غير متحققة اليوم**: لا يمكن جمع مرشحين لا وجود لهما في البنية.

## 5. الخطة المقترحة (بناءً على الـ Audit)

### المرحلة A — بنية المراحل (بدون تغيير سلوك)

إدخال سلسلة الفصل في نفس نقطة القرار، محافظة على نفس النتيجة (الاختبارات تبقى 880/880):

```
collect_candidates(trait, concrete_type, method) → Vec<Candidate>
    ↓
rank_candidates(candidates, concrete_type)      → مُرتبة حسب CandidateRank
    ↓
select_winner(ranked)                           → Winner | Ambiguous | None
    ↓
dispatch(winner)                                → اسم MIR النهائي
```

مع نوع صريح بدل الأرقام السحرية:

```rust
enum CandidateRank {
    ExactConcrete,              // 1
    ConcreteWithSatisfiedBounds, // 2
    MoreSpecializedGeneric,      // 3
    LessSpecializedGeneric,      // 4
    DefaultMethod,               // 5
}

struct Candidate {
    rank: CandidateRank,
    mir_name: String,        // sanitized "Struct#method"
    source: CandidateSource, // ConcreteImpl | GenericImpl{param, bounds} | DefaultMethod
    declared_at: NodeId,     // معيار ثانوي حتمي (ترتيب المصدر)
}
```

في هذه المرحلة: `collect_candidates` ترجع صفر/واحد مرشح فعلي (الـ impl الملموس إن وُجد، وإلا الـ default) — أي نفس السلوك الحالي تمامًا، لكن بالبنية الصحيحة. يمكن إضافة المرشحين تدريجيًا دون كسر أي شيء.

### المرحلة B — Generic Impls (المتطلب الذي كشفه الـ Audit)

1. **الـ parser**: قائمة معاملات عامة صريحة على الـ impl — `تطبيق<ت: قائمة> X لـ ت { … }` (توسعة `parse_impl_trait_statement`؛ المعاملات داخل `<>` فقط — D1، القيود بـ `+` — D3).
2. **التسجيل**: بنية موازية `generic_trait_impls: trait → Vec<GenericTraitImpl { param, bounds, methods }>` بجانب `TraitImplRegistry` الملموسة (لا كسر للبنية القائمة).
3. **المطابقة**: توحيد النوع الملموس مع معامل الـ impl العام + استيفاء القيود عبر `check_trait_bounds` — هذا يملأ المرشحين Ranks 2/3/4.

### المرحلة C — المقارنة وعدم كسر التعادل

- ترتيب المرشحين حسب `CandidateRank` فقط. ترتيب الإعلان (`declared_at`) يُستخدم **حصريًا للحتمية** (نفس النتيجة + نفس ترتيب المعالجة) — **وليس** لكسر التعادل (D7).
- تعادل حقيقي في أعلى Rank → تشخيص `Ambiguous specialization` في `trait_diagnostics.rs`.
- رسالة Coherence موحدة.

### المرحلة D — Determinism

- اختبار: بناء البرنامج نفسه بتسلسلات تسجيل/ترتيب HashMap مختلفة → MIR مطابق حرفيًا.
- اختبار لكل Rank + اختبار Ambiguous.

## 6. المراجع

- `docs/compiler/specialization-candidate-ranking.md` — مواصفة I9.2 (الـ Ranks وكسر التعادل)
- `src/arena_to_mir.rs:3013` — `resolve_trait_bound_call` (نقطة القرار الحالية)
- `src/arena_to_mir.rs:1103` — `patch_trait_bound_calls` (نقطة الإدخال)
- `src/trait_checker.rs:23` — `TraitImplRegistry` (بحاجة امتداد للمرشحين)
- `src/semantic_arena.rs:2622` — `visit_impl_declaration` (التسجيل)
- `src/parser.rs:2517` — `parse_impl_trait_statement` (بحاجة دعم bounds)
- ADR-021 — سياسة الإصدارات (v0.7.0 = اكتمال I9)
