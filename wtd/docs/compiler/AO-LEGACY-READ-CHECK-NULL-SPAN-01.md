# AO-LEGACY-READ-CHECK-NULL-SPAN-01 — فحص القراءة-أثناء-الاستعارة يختلق حياة استعارة حين تنعدم المواضع

**الحالة:** **مغلق بالقياس 2026-11-09.** قفل الشاهد (evidence gate) مُنفَّذ في `src/semantic/mod.rs::check_read_while_mutably_borrowed`؛ 3 خلايا lib جديدة + الأهداف الأربعة التي كانت حمراء صارت خضراء، والحكم في CLI لم يتغيّر.
**النطاق:** المسار الدلالي (legacy) فقط. الساحة تستخدم `ownership_pass.rs` ومواضعها من MIR، ولا تحتاج `SourceManager` لترتيب الاستخدامات.

---

## 1. العَرَض المقاس

بعد تفعيل قاعدة #104 (`AO-LEGACY-MUT-BORROW-LIVENESS-01`، قرار D = A) ظهرت أربع خلايا حمراء في حزم لم تكن حمراء قبل الإصلاح:

| الحزمة | الخلية | الرسالة |
|---|---|---|
| `test_golden_ownership` | `mut_borrow_move` (ملف `tests/golden/ownership/mut_borrow_move`) | `E30002` «لا يمكن قراءة المتغير … بينما توجد استعارة متغيرة نشطة» على برنامج قانوني |
| `ownership_field_store` | `reference_base_nested_field_store_reaches_the_pointee` | نفس الرسالة |
| `ownership_field_store` | `deref_spelled_field_store_reaches_the_pointee` | نفسها |
| `ownership_field_store` | `deref_spelled_nested_field_store_reaches_the_pointee` | نفسها |

البرامج الأربعة بالشكل نفسه: `متغير ر = &متحرك (خ)` → تخزين عبر `ر` → `اطبع(خ…)`. أي **لا قراءة بينما الاستعارة حيّة** في أي موضع حقيقي؛ الاستعارة تنتهي قبل القراءة.

**الشاهد الحاسم:** الملف نفسه يُقبل بيناري CLI (`target/debug/shahin.exe tests/golden/ownership/mut_borrow_move`) لأنه يحقن `SourceManager` (`src/main.rs:2395`). الرفض يقع فقط في الحزم التي تبني `SemanticAnalyzer::new()` بلا `with_span_source` (`tests/common/pipeline.rs::run_pipeline`، و`tests/ownership_field_store.rs::lower_production`).

## 2. السبب الجذري (مقيس)

- `crate::ownership::Location` يترتب بـ`Ord` على `(line, column, seq)`.
- `Location::from_span` يضع `seq = 0`؛ `update_last_use` يمنح المواضع الوهمية `(0,0,0)` تسلسلاً متزايداً عبر `next_seq`.
- `is_borrow_live_at` يقارن `*location <= end`. حين تكون كل المواضع `(0,0)` — بلا `SourceManager` — يتساوى بدء الاستعارة مع آخر استخدام للحامل ومع موضع القراءة، فيرى الفحص **كل استعارة ذات حامل حيّةً عند كل قراءة**.
- توثيق `Location::dummy()` نفسه يقول: "Preserves the old conservative behaviour (everything compares live)".

إذن الفحص الجديد لم يقرأ حياةً مزعومة من البرنامج، بل من غياب الأدلة الموضعية. المبدأ القائم في الملف نفسه (سابقاً على هذا الإصلاح) أن نقل-أثناء-استعارة وتخزين-التصريح تُتركا لقناة MIR/NLL لأن «أوراكل الحياة في الواجهة لا يستطيع إثبات انتهاء الاستعارة» — والسبب نفسه ينطبق هنا حرفياً.

## 3. الإصلاح (قفل الشاهد)

في `check_read_while_mutably_borrowed`:

```rust
let Some(span) = span else {
    return;
};
```

أي: لا حكم بلا موضع. الفحص يبقى **مسلّحاً** كلما وُجد موضع حقيقي (كل نداءات CLI، وكل شاهد #104 المشتق من CLI)، ولا يختلق حياة استعارة في حزم بلا `SourceManager`. لم يُخفَّف أي شرط آخر، ولم يُغيَّر حكم قبول/رفض في أي مسار يملك مواضع.

## 4. الأدلة بعد الإصلاح

| القياس | النتيجة |
|---|---|
| `cargo test --lib` خلايا جديدة | 3/3 — `null_resolver_read_check_does_not_invent_liveness`، `real_positions_still_refuse_a_read_under_a_live_unique_borrow`، `real_positions_accept_a_read_after_the_holder_last_use` |
| `test_golden_ownership` | 12/12 |
| `ownership_field_store` | 11/11 (كانت 8/11) |
| `ao_mir_borrow_region` | 6/6 — شواهد #104 على CLI ما زالت ترفض بالرسالة نفسها |
| `e1_dead_holder_terminal_rejection` | 3/3 |
| `ownership_r3b` / `ownership_r3b6` | 18/18 و21/21 (الثلاثة الحمراء القديمة E1 أُعيدت صياغتها، انظر ملف E1) |
| CLI على `mut_borrow_move` | rc=0 كما قبل الإصلاح (الحكم لم يتغيّر) |

## 5. ما لم يتغيّر

- حكم #104 نفسه: قراءة حقيقية تحت حامل حيّ تُرفض على CLI (`tests/ao_mir_mut_holder_read.sha`، `ao_mir_p5_move_while_borrowed.sha`).
- G2 لم يُعَد قياسه في هذه الشريحة منفرداً؛ الشريحة التالية (`AO-LEGACY-OPTION-RETURN-ANNOT-01`) قاسته بعد التغييرين معاً: **137/9/0**، مطابق لأساس ما قبل السلسلة.

## 6. البقايا

- الحزم التي تبني محللاً بلا مواضع تبقى **غير قادرة** على إثبات انتهاء استعارة؛ القرار العمدي أن تترك القناة الطرفية (بوابة الملكية على MIR + NLL) هذا الحكم، لا أن تخترعه الواجهة.
- لا خلية تحرس انحداراً في الاتجاه المعاكس (أي أن الفحص قد يصبح أصمّ لو أُزيل حقن `SourceManager` من CLI). حارس ذلك هو خلايا #104 نفسها، وهي CLI-مقاسة.
