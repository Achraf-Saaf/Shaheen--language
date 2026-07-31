# Specialization: Candidate Ranking (I9.2)

> وثيقة تصميم لخوارزمية اختيار الفائز في التخصص (Specialization).
> **تُثبَّت القواعد هنا قبل التنفيذ** — الكود يترجم هذه المواصفات، ولا يتخذ قرارات أثناء البرمجة.

| الحقل | القيمة |
|--------|--------|
| **المرحلة** | I9.2 |
| **التاريخ** | 2026-07-31 |
| **المرجع** | v0.6.0 (Architecture Epoch) |
| **الحالة** | Design Spec معتمدة — Phase A (بنية المرشحين) منفّذة ومختبَرة |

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
| Rank 1 (exact concrete) vs Rank 5 (default) | ✅ منفّذ (Phase A — `RegistryCandidateProvider` / `DefaultCandidateProvider`) |
| Rank 6 (no candidate → error) | ✅ منفّذ (Phase A — `SelectionError::NoCandidates` → `unresolved_trait_call`) |
| Ambiguous (تساوي في نفس الـ Rank) | ✅ منفّذ (Phase A — `select_winner` → `overlapping_impl` diagnostic) |
| Determinism (معيار ثانوي + مفتاح حاسم) | ✅ منفّذ (Phase A — `rank_candidates`: Rank ثم declared_at ثم mir_name) |
| Rank 2 (concrete with satisfied bounds) | ⬜ **I9.3** — يحتاج قيد `حيث` في النحو |
| Rank 3/4 (generic impls — أضيق/أعم) | ⬜ **I9.3** — يحتاج تسجيل generic impls في الـ registry |

## التخطيط التنفيذي (Mapping to Code)

| المكوّن | الدور في I9.2 |
|---------|--------------|
| `src/arena_to_mir.rs` — `CandidateProvider` / `Candidate` / `CandidateRank` | بنية جمع المرشحين وتصنيفهم (Phase A) |
| `src/arena_to_mir.rs` — `RegistryCandidateProvider` | مصدر Rank 1 من `TraitImplRegistry` (بديل `resolve_trait_bound_call`) |
| `src/arena_to_mir.rs` — `DefaultCandidateProvider` | مصدر Rank 5 (الطرق الافتراضية، مفتاح `Trait@method`) |
| `src/arena_to_mir.rs` — `CompositeProvider` | دمج المصادر بترتيب أولوية ثابت (منفّذ، الإضافة المعلّقة لاحقًا) |
| `src/arena_to_mir.rs` — `rank_candidates` / `select_winner` / `SelectionError` | الترتيب، كسر التعادل، خطأ Ambiguous |
| `src/arena_to_mir.rs` — `patch_trait_bound_calls` | نقطة التطبيق: جمع → ترتيب → اختيار → إرسال (dispatch) |
| `src/trait_checker.rs` — `TraitImplRegistry` | مصدر المرشحين (impls) — **مجمّد (Frozen)** كـ trait → type → methods |
| `src/trait_resolution.rs` | تحليل قوائم الـ impls وتصنيفها إلى Ranks — يُستكمل في I9.3 |
| `src/trait_diagnostics.rs` | رسالة Ambiguous specialization الموحدة (يُعاد استخدام `overlapping_impl`) |
| `src/name_sanitizer.rs` | مفاتيح الـ registry الخام `Struct#method` → أسماء MIR القياسية |

## معايير القبول (Acceptance Criteria)

1. اختبار لكل Rank على حدة: concrete wins، bounds satisfied، generic أضيق/أعم، default fallback، error.
2. اختبار Ambiguous (تساوي حقيقي في الـ Rank) → تشخيص Coherence.
3. اختبار Determinism: تكرار البناء لنفس البرنامج → MIR مطابق حرفيًا.
4. جميع اختبارات v0.6.0 (880 ناجحة / 0 فاشلة) تبقى خضراء — لا Regression.

> **Phase A (منفّذ)**: البنود 2–4 خضراء + Ranks 1/5/6 (889 اختبارًا ناجحًا / 0 فاشلة).
> **Phase B (I9.3)**: البند 1 للـ Ranks 2/3/4 — يتطلب تعديل النحو بقيد `حيث` (أمر معماري ADR-009).

## المراجع

- ADR-020 — Roadmap Renumbering (Generics قبل Specialization)
- `docs/compiler/trait-resolution.md` — آلية حل استدعاءات الصفات
- `docs/compiler/performance-baseline.md` — خط الأساس (880/880)
- ADR-021 — سياسة الإصدارات (v0.7.0 = اكتمال Specialization)
- `docs/compiler/i9-2-impl-selection-audit.md` — تدقيق آلية اختيار الـ impl الحالية (قبل Phase A)
- `docs/compiler/decisions/ARCHITECTURE_DECISIONS.md` — ADR-022 (نطاق I9.2: بنية المرشحين بلا تغيير نحو)
