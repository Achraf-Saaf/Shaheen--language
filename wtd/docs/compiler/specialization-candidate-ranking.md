# Specialization: Candidate Ranking (I9.2)

> وثيقة تصميم لخوارزمية اختيار الفائز في التخصص (Specialization).
> **تُثبَّت القواعد هنا قبل التنفيذ** — الكود يترجم هذه المواصفات، ولا يتخذ قرارات أثناء البرمجة.

| الحقل | القيمة |
|--------|--------|
| **المرحلة** | I9.2 |
| **التاريخ** | 2026-07-31 |
| **المرجع** | v0.6.0 (Architecture Epoch) |
| **الحالة** | Design Spec — معتمدة للتنفيذ |

---

## الهدف (Purpose)

عند استدعاء generic method عبر قيد صفة — مثل `x.اسم()` حيث `x: ت` و `ت: قابل_للوصف` — قد يوجد أكثر من impl مؤهل لتقديم `اسم`. الهدف: اختيار **فائز واحد** بطريقة **حتمية (deterministic)** وموثقة، لكل طريقة على حدة (per-method).

## السياق (Context)

I9.1 ثبّت القاعدة الأولى: override الملموس (concrete impl) يتغلب على الطريقة الافتراضية للصفة، لكل طريقة، مع فصل حتمي. هذا يغطي مستوى واحدًا فقط من المقارنة (concrete vs default).

I9.2 يعمّم إلى **ترتيب مرشحين كامل** (Candidate Ranking) يغطي الحالات التي قد توجد فيها impls عامة (generic blanket impls) بجانب impls ملموسة، أو impls بقيود (bounds) مختلفة التخصص.

## خوارزمية الاختيار (Candidate Ranking)

كل impl مؤهل يقدم الطريقة `اسم` يُصنّف في درجة (Rank) من 1 إلى 6. **الفائز = أقل رقم (أعلى أولوية)**.

| Rank | الفئة | الوصف | مثال (صفة قابل_للوصف) |
|------|-------|-------|----------------------|
| 1 | Exact concrete impl | تطابق تام مع الأنواع الملموسة الفعلية للمتغير | `تطبيق قابل_للوصف لـ عدد { دالة اسم() كـ نص { ارجع "42" } }` |
| 2 | Concrete impl with satisfied bounds | impl على نوع ملموس، وجميع قيوده مستوفاة | `تطبيق قابل_للوصف لـ مصفوفة[عدد] { … }` مع استيفاء قيود العنصر |
| 3 | More specialized generic impl | impl عام يغطي مجموعة فرعية من الحالة (أضيق) | `تطبيق قابل_للوصف لـ T حيث T: قائمة { … }` |
| 4 | Less specialized generic impl | impl عام أعم | `تطبيق قابل_للوصف لـ T { … }` |
| 5 | Default trait method | الطريقة الافتراضية المعرّفة داخل الصفة | `صفة قابل_للوصف { دالة اسم() كـ نص { ارجع "افتراضي" } }` |
| 6 | Error (no candidate) | لا يوجد أي مرشح | لا impl ولا طريقة افتراضية → خطأ Coherence/Unresolved |

## قواعد كسر التعادل (Tie-breaking)

1. **الفائز واحد فقط** — لا يوجد مفهوم "أكثر من فائز".
2. **تعادل في نفس الـ Rank** → خطأ **Coherence / Ambiguous specialization** (تشخيص موحد عبر `trait_diagnostics`).
3. **الحتمية**: لنفس البرنامج، نفس النتيجة دائمًا، بغضّ النظر عن ترتيب التكرار في الـ registries.

## الحتمية (Determinism)

- ترتيب **جمع المرشحين** ثابت — لا اعتماد على ترتيب إدراج الخرائط في `TraitImplRegistry`.
- عند تساوي الـ Rank، يُطبَّق معيار ثانوي مُعرَّف (مثل ترتيب الإعلان في المصدر) **قبل** الحكم بالتعادل.
- أي تعادل فعلي بعد المعيار الثانوي = **Ambiguous** — وليس "أول مرشح يصل".
- نفس المدخلات (نفس شجرة الـ AST + نفس الـ `SemanticArena`) → نفس خرج MIR تمامًا. يُختبر ببناء متكرر ومطابقة الناتج.

## الوضع الحالي (Current vs Target)

| المستوى | الحالة |
|---------|--------|
| Rank 1 (exact concrete) vs Rank 5 (default) | ✅ منفّذ في I9.1 (`patch_trait_bound_calls` / `resolve_trait_bound_call`) |
| Rank 6 (no candidate → error) | ✅ منفّذ (I8.3 — trait bound error) |
| Rank 2 (concrete with satisfied bounds) | ⬜ هدف I9.2 |
| Rank 3/4 (generic impls — أضيق/أعم) | ⬜ هدف I9.2 |
| Tie-breaking + Ambiguous diagnostic | ⬜ هدف I9.2 |

## التخطيط التنفيذي (Mapping to Code)

| المكوّن | الدور في I9.2 |
|---------|--------------|
| `src/arena_to_mir.rs` — `resolve_trait_bound_call` / `patch_trait_bound_calls` | نقطة تطبيق الترتيب واختيار الفائز |
| `src/trait_checker.rs` — `TraitImplRegistry` | مصدر المرشحين (impls) |
| `src/trait_resolution.rs` | تحليل قوائم الـ impls وتصنيفها إلى Ranks |
| `src/trait_diagnostics.rs` | رسالة Ambiguous specialization الموحدة |
| `src/name_sanitizer.rs` | مفاتيح الـ registry الخام `Struct#method` → أسماء MIR القياسية |

## معايير القبول (Acceptance Criteria)

1. اختبار لكل Rank على حدة: concrete wins، bounds satisfied، generic أضيق/أعم، default fallback، error.
2. اختبار Ambiguous (تساوي حقيقي في الـ Rank) → تشخيص Coherence.
3. اختبار Determinism: تكرار البناء لنفس البرنامج → MIR مطابق حرفيًا.
4. جميع اختبارات v0.6.0 (880 ناجحة / 0 فاشلة) تبقى خضراء — لا Regression.

## المراجع

- ADR-020 — Roadmap Renumbering (Generics قبل Specialization)
- `docs/compiler/trait-resolution.md` — آلية حل استدعاءات الصفات
- `docs/compiler/performance-baseline.md` — خط الأساس (880/880)
- ADR-021 — سياسة الإصدارات (v0.7.0 = اكتمال Specialization)
