# AO-ARENA-LOOP-FIELD-READ-DROP-01 — نتيجة قراءة حقل نصي محمولة عبر الحلقة بلا إسقاط (Arena)

**الحالة:** **مغلق** (#31 في متتبع SRP-01، أُغلق 2026-11-15 بسلسلة كاملة خضراء). عيب **عام سابق لـ#28**، مثبت بشاهد تحكم، مستقل عن القراءة المفهرسة.
**الاكتشاف:** 2026-11-14، أثناء تحقق شهود #28 (W6) على الثنائي المجمّد `5cd68c3b…`، وأعيد قياسه على ثنائي سلسلة التحقق `0f4929b5…` (debug).
**الاتجاه قبل الإصلاح:** fail-closed — البوابة ترفض soundly؛ لا تسريب صامت في برنامج مقبول.
**الإصلاح:** موقع إنتاجي واحد في `src/nll.rs` (تعميم نمط `Terminator::Call` ليربط `target`)، ثنائي debug `3da167d5…` وrelease `29e96e03…`.

## الشاهد (Witness)

```sha
هيكل شخصيه { اسم: نص, عمر: عدد }
دالة الرئيسية() {
    متغير م = [شخصيه { اسم: "أ", عمر: 1 }، شخصيه { اسم: "ب", عمر: 2 }، شخصيه { اسم: "ج", عمر: 3 }];
    لكل فهرس من 0 الى 2 {
        اطبع(م[فهرس].اسم);
    }
}
```

- Legacy: يقبل وينفذ، يطبع أ،ب،ج، rc 0.
- Arena (قبل الإصلاح، بعد #28): البوابة **Reject** بـ`OGA-DROP-MISSING-DROP` على نتيجة قراءة الحقل النصي (Str) المحمولة عبر الحلقة.
- Arena (بعد الإصلاح): **Accept**، يطبع أ،ب،ج، rc 0، إسقاط واحد للمحلّي النصي — مطابق Legacy.

قبل #28 كان الشكل نفسه مرفوضًا عند **lowering** بـ`AO-ARENA-INDEX-OWNED-VALUE-CONTEXT`؛ بعد #28 صار الرفض عند **البوابة** (missing-drop). كلا الحالتين fail-closed؛ لا حكم مقبول تحرّك.

## mechanism (الآلية المقاسة)

قراءة حقل `نص` تُنتج نتيجة strdup'd مملوكة (نسخة مستقلة). في جسم الحلقة:

1. المؤقت الهيكلي (نسخة العنصر العميقة) يُسقَط مرة واحدة — صحيح.
2. نتيجة قراءة الحقل (Str) لا تُسقَط:
   - `nll.rs` ‏`insert_automatic_drops` يتخطى استدعاءات `destination: None` (استدعاء `اطبع` void) عند حدود terminator (`src/nll.rs:2035` كان يشترط `Some((_, target))`)، فلا يجدول إسقاطًا بعد الاستدعاء؛
   - ولا يلتقطها كنس الخروج من النطاق عند نهاية الحلقة.
3. البوابة ترى توكنات heap بلا تحرير مقابل → `OGA-DROP-MISSING-DROP` (رفض soundly لتسريب لكل تكرار).

## شاهد التحكم (يثبت العمومية والسبقية)

`control/ctrl_nonindexed_loop.sha` — قراءة حقل نصي **غير مفهرسة** `ن.اسم` في الحلقة نفسها:

- Arena (قبل الإصلاح): نفس الرفض `OGA-DROP-MISSING-DROP` (local 4، type 7=Str).
- خارج الحلقة (straight-line، `control/ctrl_nonindexed_line.sha`): المساران يقبلان.

الاستنتاج: الفجوة **عامة** لنتائج قراءة الحقول النصية المحمولة عبر الحلقة، غير مرتبطة بالفهرسة ولا بـ#28، وكانت موجودة قبل #28 (الشكل غير المفهرس كان يرفض دائمًا). التحقيق الكامل (C1–C4، كلا المسارين، `SHAHIN_NLL_DBG=1`) في `.temp/regress/w2_31_loop_drop/INVESTIGATION_RESULTS.md`؛ السبب الجذري مثبت بأربعة أدلة كودية+قياسية: `drop_scope_locals` يكنس روابط `define_var` المسماة فقط، وكنس العودة يستثني المؤقّت عبر `AO-ARENA-SWEEP-MUST-INIT-01` (مسار صفر-التكرار/الفرع الشقيق)، وفرع nll يطابق `destination: Some` فقط، وLegacy ينجو لأن مُخفِّضه يكنس **كل** محلّيات الكتلة.

## الإصلاح (موقع واحد، أدنى، من جهة المنتج)

`src/nll.rs`، فرع حدّ الـterminator في `insert_automatic_drops`:

```rust
// قبل:
if let Terminator::Call { args, destination: Some((_, target)), .. } = &block.terminator {
// بعد:
if let Terminator::Call { args, target, .. } = &block.terminator {
```

يربط حقل `target: BlockId` (الموجود لكلا حالتي `destination`) بدل استخراجها من `destination: Some`. كل مواقع البناء `destination: Some((p, t))` مع `target: t` (متطابقان) ⇒ التعميم **حافظ للسلوك** للاستدعاءات القيمة-المُعادة، ويضيف حالة `destination: None` (الفراغية) المفقودة. بقية المنطق بلا تغيير: `is_copy_argument`، `already_dropped` (في كتلة الهدف)، `F-WRITE1 insert_idx` (أول Assign/StorageDead للمحلّي في الهدف)، إدراج `Drop(place, DROP_ID_UNASSIGNED)`، تحديث `pos`. كتلة الاستمرار **صحيحة مساريًا**: تُبلَغ فقط في التكرارات التي أنشأت المؤقّت، لا على مسار صفر-التكرار. Legacy محمي: `already_dropped` + أن last_use لمؤقّتات Legacy هو إسقاط المُخفِّض الداخلي (لا حدّ الاستدعاء) ⇒ الفرع لا يشتعل لها. **لا** تعديل آخر: لا بوابة، لا مُخفِّض، لا قواعد ملكية، لا nll آخر. ليس تضعيفًا للملكية — يُضيف تدميرًا مفقودًا (يحسّن الصحة).

**تحكّم INTEGRITY:** ‏`control_nll_delta.py` يثبت أن فرق `nll.rs` عن تجميد #28 == الموقع الواحد فقط (عكس التعليق+النمط يعيد بصمة manifest ‏`f674b4e4…` بالضبط). الرموز الإضافية في diff التراكمي (`live_out`/`complete_conditional_text_move_drops`) عمل #28 سابق، ليست من #31.

## التحقق (السلسلة الكاملة على تجميد debug جديد `3da167d5…`)

السلسلة في `.temp/regress/w2_31_loop_drop/chain/`، الأساس `w2_19_ast_fix`، ‏36892 بصمة مصدر بلا تغيير والشحن مطابق للتجميد قبل وبعد:

- **الشهود C1–C4 + W1–W8 (كلا المسارين، debug ثم release `29e96e03…`، نتائج متطابقة):** C1 مستقيم Accept بإسقاط **واحد** (لا ازدواج)، C2 حلقة مفهرسة Accept (6 مواقع)، C3 حلقة **غير مفهرسة** Accept (الحالة العامة، 3 arena/2 legacy)، C4 فرع Accept (4 مواقع) — كلها `drop_violation=0`/`dblfree_violation=0`/`drop_gap=0`. W6 يتحول Accept على Arena مطابق Legacy؛ W5/W8 يبقيان رفضهما المستقل (#32/#29).
- **خلايا انحدار:** 4 خلايا جديدة في `tests/arena_nll_partial_drop_coverage.rs` (C1–C4، مساران، تؤكد إسقاطًا واحدًا وsoundness) ⇒ الهدف 9 passed + 1 ignored.
- **G2** (تكافؤ دلالي، 146): ‏137 AGREE / 9 SAME_VERDICT_DIFF_SET / 0 VERDICT_SPLIT، **مطابق بايتًا ببايت** للأساس (verdict.tsv وoutcomes.tsv)، صفر صف متغيّر.
- **G3** (146 برنامجًا، 13 نافذة طازجة): ‏145 MATCH / 1 MISMATCH (`combined.sha` ‏CODEGEN-LLC المسمّى)، **مطابق بايتًا ببايت**، `changed_rows=[]`، ‏`cmp` مستقل مطابق.
- **Observable:** ‏16 MATCH / 107 CONTRACT-DIFF / 23 NOT-OBSERVED. صفر انزياح حكم بوابة/توفر/بايت Legacy، ‏20/20 فحص CFG خام MATCH. مقابل ما بعد #28 مباشرة: ‏246 MATCH / 1 CONTRACT-DIFF — **تحوّل واحد منسوب لـ#31**: `diagnostic.sha` arena ‏`drop_violation 1→0`، ‏`OGA-DROP Failed→Satisfied`، ‏+1 `Drop(local 5)`، الحكم **Reject ثابت** بسبب رفض مستقل `OGA-DEREF-STORE-SHARED-REF`؛ legacy مطابق بايتًا. موثّق صفًا-بصف في `OBSERVABLE_ADJUDICATION.md`.
- **Suite:** ‏**259 هدفًا / 4428 ناجحًا / 43 متجاهلًا / 17 اسم فشل مطابق للأساس** (added=[] وremoved=[]، الأهداف التسعة الفاشلة نفسها بالاسم)، green_successful_targets=4233 (‏4229+4 خلايا #31).
- **Lib:** ‏2055/0/7. **Gate:** ‏211/211 (`cargo test --lib ownership_gate`، ‏0 فشل).

**خطأان معلنَان في الأداة لا نتيجتان منتجيتان** (موثّقان في `chain/INSTRUMENT_NOTE.md`): (1) سائق G3 exited 1 لأن تأكده الأخير ضمّن مسار POSIX داخل `Path()` في Python على Windows (لا يحوّله MSYS2) — القياس نفسه نجح (145/1) وأُعيد التحقق بـ`cmp` مستقل وصُحّح السائق؛ (2) أول suite فسُد بتزامن سلسلتين (TaskStop لم يقتل طفل `run_suite.sh` اليتيم + إعادة إطلاق nohup) فتشاركا السجل و`test-tmp` (496 done/2 ALL DONE/green 6173/red 18 باسمَي e2e زائدَين من تصادم tmp) — **رفضه حارس `len(done)==target_count`**، عُزلت الأدلة وأُعيد تشغيل suite واحدة معزولة نظيفة (259/4428/43/17). لا تعديل إنتاج/اختبار/corpus في أي منهما.

## الحدود (ملزمة)

- «صفر أخطاء ملكية» ≠ «اكتمال تغطية الملكية». هذا إصلاح تسريب مؤقّت واحد الصنف (نتيجة قراءة حقل نصي مملوكة محمولة عبر حلقة/فرع ومستهلكة باستدعاء فراغي)، **لا** تغطية ملكية عالمية.
- كل صف منفَّذ ما زال `0 indexed stores checked`؛ فجوة أدلة الملكية وOption B (#21) مفتوحان وتنفيذ Option B يتطلب **تصريحًا منفصلًا**.
- #29 (المسار الحقلي المتداخل)، #30 (توحيد سطح التشخيص)، #32 (false-Copy مشترك) **مستقلة ومفتوحة** — لم يمسّها #31.
- لا تصديق Arena، لا تقاعد Legacy، لا توقيع v2.4 قبل G7. **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY** قائمة.
- أي تحوّل حكم في السلسلة نُسب لـ#31 بالبرنامج والرمز (diagnostic.sha arena فقط)، ولم يُعاد baselined بصمت.

## الأدلة

`.temp/regress/w2_31_loop_drop/INVESTIGATION_RESULTS.md` و`FIX_DESIGN_PREREGISTRATION.md` و`investigate/` (C1–C4)،
`.temp/regress/w2_31_loop_drop/chain/` (التجميد `3da167d5…`، G2/G3/observable/suite/gate، `INSTRUMENT_NOTE.md`، `OBSERVABLE_ADJUDICATION.md`)،
`.temp/regress/w2_28_read/verify_take2/W6_loop_read.*` و`control/ctrl_nonindexed_*` (الشاهد الأصلي والتحكم)،
`tests/arena_nll_partial_drop_coverage.rs` (خلايا الانحدار الأربع).