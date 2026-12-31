# SH-UNIFICATION-01 — المرحلة 4 / #119: تغطية بوابة الملكية على فحوصات NLL/borrow في المدونة

> الحالة: مُنجَز ومُقاس. خط الأساس المجمّد: `docs/compiler/phase4-baseline/gate-coverage.tsv`
> (146 صفاً)، وأداة إعادة القياس: `docs/compiler/phase4-baseline/gate_coverage.sh`.
> تاريخ القياس: 2026-11-05.

## 1. السؤال الذي تجيب عنه هذه الورقة

بوابة الملكية النهائية (`OwnershipForward`) تحمل كاشفات NLL/borrow خاصة بها
(`evaluate_nll` عبر `detector_nll::analyze_nll`، و`evaluate_borrow` مع OGA-07).
السؤال: **هل هذه الكاشفات تعمل فعلاً على مدونة المشروع الحقيقية (146 برنامجاً)، أم
أنها تعمل على المتن فقط؟** وماذا يعني «تغطية» حين لا يصل برنامج إلى البوابة؟

## 2. المنهج

لكل برنامج في مدونة G2 (كل ملفات `compiler/*.sha` و`src/stdlib/*.sha` و
`tests/ast_100/*.sha` = 146 ملفاً) نُشغّل المُصرِّف الحقيقي:

```
shahin --force --dump-gate-report <program>
```

- `--dump-gate-report` يُخرج `[GATE-REPORT] verdict=…` و`[GATE-STATS] …` لكل العدادات.
- `--force` ضروري لأن جزءاً من المدونة يُرفض قبل مرحلة الملكية؛ بدونه لا تعمل البوابة
  ولا يقول الصف شيئاً عن التغطية. الحكم المسجّل هو حكم البوابة نفسه، و`--force`
  يُعطّل توليد الـbackend فقط.
- تُسجَّل أيضاً إشارات الطبقة الدنيا (`E30003` وتشخيصات الاقتراض) عدّاً منفصلاً:
  هي التغطية التي يوفّرها الـlowering حالياً، والبوابة يجب أن تصل إليها وتتجاوزها.

الأعمدة في `gate-coverage.tsv`: `name, readable, verdict, nll_checked, nll_uncovered,
nll_violation, borrows_checked, borrows_classified, borrow_unresolved,
borrow_false_record, borrow_false_promise, uam_checked, moves_classified,
false_move, false_copy, lower_uam, lower_borrow, exit`.

## 3. النتيجة المقاسة

| الصنف | العدد | المعنى |
| --- | --- | --- |
| `Accept` | 128 | البوابة قبلت |
| `Reject` | 4 | رفضٌ بإشارة ملموسة من البوابة |
| `Unavailable` | 4 | لا جسم MIR ليُفحص — فجوة دليل صريحة (كانت `Reject` مُلفَّقاً قبل هذا العمل) |
| `NO-GATE` | 10 | رُفضت في بوّابة التركيب (M1): 99×`E10001` و2×`E10002` — لا تصل الملكية |
| **الإجمالي** | **146** | |

### 3.1 البرامج التي تُشغّل فعلاً كاشفَي NLL/borrow (6)

| البرنامج | الحكم | borrows_checked | borrows_classified | nll_checked | nll_violation | nll_uncovered |
| --- | --- | --- | --- | --- | --- | --- |
| `compiler/combined_self_host.sha` | Reject | 42 | 21 | 21 | 1 | 0 |
| `compiler/ast_validator.sha` | Reject | 18 | 9 | 9 | 1 | 0 |
| `compiler/lexer.sha` | Reject | 14 | 7 | 7 | 10 | 0 |
| `compiler/ast_printer.sha` | Reject | 6 | 3 | 3 | 1 | 0 |
| `compiler/combined.sha` | Accept | 4 | 2 | 2 | 0 | 0 |
| `compiler/lexer_state.sha` | Accept | 4 | 2 | 2 | 0 | 0 |

قراءة الجدول:

- `borrows_checked` يعدّ **الحدث والسجل معاً** (OGA-07 يقابل كل `Rvalue::Borrow`
  بـ`BorrowData`)، لذلك `borrows_checked = 2 × borrows_classified` في كل صف نظيف.
- `nll_checked = borrows_classified` في البرامج الستة: **كل متغيّر اقتراض مُصنَّف
  مغطّى بعمل NLL**، و`nll_uncovered = 0` في المدونة كلها.
- `lexer.sha` وحده ينتج 10 اختراقات NLL — أي أن الكاشف ينتج حكماً حقيقياً من
  الأدلة، لا مجرد عدّاد.

### 3.2 البرامج التي لا تُشغّل الكاشفين — ولماذا

- **125 برنامجاً** بلا أي نشاط كاشف (`nll_checked = 0`, `borrows_checked = 0`).
  غالبيتها (`tests/ast_100` = 100 ملف) برامج متناهية الصغر بلا اقتراض، والبقية
  ملفات مكتبة لا تُخفض أجسامها (البند 4).
- **5 برامج** فيها حركات MIR بلا تعليمات اقتراض (`diagnostic.sha`, `token_stream.sha`,
  `span.sha`, `شبكة.sha`, `مفاتيح.sha`). كل `&` فيها في **تعليقات نوع المعامل**
  (`&T`) وليس تعبير اقتراض (`&place`)، فلا يوجد ما يفحصه كاشف الاقتراض — وهذا ليس
  نقصاً بل غياب موضوع الفحص.

### 3.3 العيب الذي كشفه القياس: حكم مُلفَّق عند غياب جسم MIR

أربعة برامج مكتبية (`قوائم.sha`, `متجهات.sha`, `مجموعات.sha`, `مزامنة.sha`) كل
دوالها **عامة (generic) وغير مُستنسخة (not instantiated)**، فلا يُخفض لها جسم:
الـMIR المُسلَّم يحوي `shahin_main` فارغاً فقط (`functions: 0` في `مجموعات.sha`، أو
دالة واحدة بلا أي تعليمة في الثلاثة الأخرى). لكن جداول الحقائق القانونية تحمل وعود
نقل/اقتراض لهذه الدوال، فكانت البوابة تصنّفها:

```
[OGA-BORROW-FALSE-PROMISE] golden BorrowFact #FactId(1) … never materialized …
[OGA-MOVE-FALSE-COPY] golden MoveFact #FactId(0) … the semantic transfer promise is false Copy
```

هذا **اختلاق حكم من غياب الدليل**: لم يُنفَّذ الاقتراض ولا نُقض، ببساطة لم يُخفض
الجسم. عقيدة البوابة نفسها توجب `Unavailable`، لا `Failed`.

### الإصلاح: `AO-GATE-NO-CARRIER-BODY-01`

في `src/ownership_gate.rs` أُضيفت دالة بنيوية واحدة:

```rust
fn mir_has_carrier_bodies(mir_functions: &[MirFunction]) -> bool {
    mir_functions.iter().any(|f| f.blocks.iter().any(|b| !b.instructions.is_empty()))
}
```

وفي المواضع الثلاثة التي تقيس الوعود مقابل السجلات
(`evaluate_uam` false-Copy, `evaluate_move` false-Copy, `evaluate_borrow` false-promise):
حين لا يوجد أي جسم مُسلَّم، تُسجَّل الحقيقة كـ`evidence gap`
(`OGA-UAM-UNRESOLVED` / `OGA-MOVE-UNRESOLVED` / `OGA-BORROW-UNRESOLVED`) وتُزاد
`unresolved`، ولا تُزاد عدادات الرفض الملموس.

النتيجة: `Reject` → `Unavailable` (exit 2) في الأربعة، والرفض قائم (البوابة لا تقبل
أبداً بلا دليل)، لكن سببه صار صادقاً: «لم أستطع الفحص» بدل «أنت خالفت».

## 4. المتبقي المصرَّح به (لا يُخفى)

1. **أجسام الدوال العامة لا تصل إلى MIR على أي مسار** (legacy وarena: كلاهما يُخرج
   `functions: 0` لـ`مجموعات.sha`). تغطية اقتراضاتها تتطلب تخفيض أجسام generic
   (monomorphization أو تخفيض بلا استنساخ للفحص) — عمل معماري مستقل، لا يُخفى وراءه
   الإصلاح الحالي.
2. **جداول الحقائق لا تحمل هوية الدالة الحاضنة**: لذلك القاعدة القابلة للإثبات الآن
   هي «لا جسم مُسلَّم إطلاقاً ⇒ فجوة دليل». الحالة الأضيق — حقيقة لدالة عامة غير
   مُستنسخة داخل ملف **يحتوي أجساماً أخرى مُخفضة** — ما تزال تُصنَّف كما كانت. سدّها
   يتطلب إضافة اسم الدالة (أو نطاقها) إلى `MoveFact`/`BorrowFact`، وهو تغيير بنيوي
   لاحق.
3. **اتجاه الحركات في `combined_self_host.sha`**: البوابة تسجّل 3 `false Move`
   (حركات MIR بلا سجل حامل) و1 `nll_violation`. هذه إشارات حقيقية من جسم مُخفض
   (تختلف عن العيب أعلاه) وتُترك مكشوفة كما هي؛ إغلاقها عمل على محور الحركة لا على
   تغطية NLL/borrow.
4. **`OGA-NLL`/`OGA-DROP`/`OGA-DBLFREE` تُعيد `Satisfied` على MIR بلا أجسام**
   («0 عقدة مُتحققة»). ليس ثغرة أمان لأن `OGA-UAM/MOVE/BORROW` تجعل الحكم الكلي
   `Unavailable`، لكنها صياغة مُضللة تُترك للتسجيل.
5. **10 برامج مدونة لا تصل إلى الملكية** بسبب بوّابة التركيب M1 (`E10001`/`E10002`).
   إصلاح نحو تلك الملفات يوسّع التغطية تلقائياً، وهو خارج نطاق #119.

## 5. التثبيت (اختبار المدونة)

`tests/phase4_gate_corpus_coverage.rs` يثبّت أربع خلايا (تشغيل المُصرِّف الحقيقي
على ملفات المدونة نفسها):

| الاختبار | ما يثبّته |
| --- | --- |
| `corpus_lexer_exercises_nll_and_rejects_with_real_evidence` | `lexer.sha`: Accept، محور اقتراض مكتمل (2 حدث/2 سجل)، `nll_violation = 0` (اسم الخلية محفوظ لسجل الأسماء الحمراء) |
| `corpus_ast_validator_exercises_nll_and_rejects_with_real_evidence` | `ast_validator.sha`: نفس الخصائص؛ الاختراق القديم كان `StorageDead(0)` لمنعطف **وسيط** (اسم الخلية محفوظ) |
| `corpus_lexer_state_accepts_a_clean_borrow_program` | `lexer_state.sha`: Accept مع اقتراضات نظيفة مغطاة |
| `corpus_library_without_lowered_bodies_is_an_evidence_gap_not_a_violation` | `مجموعات.sha`: Unavailable، `false_copy = 0`، `borrow_false_promise = 0`، والسبب مذكور |

«محور اقتراض مكتمل» = `borrows_checked == 2 × borrows_classified` و
`nll_checked == borrows_classified` و`nll_uncovered = 0` و`borrow_unresolved = 0`
و`borrow_false_record = 0` و`borrow_false_promise = 0`.

**تصحيح مثبَّت 2026-12-14 (اعتماد مراجعة عقد):** صفّا `lexer.sha` و`ast_validator.sha`
في `gate-coverage.tsv` سبقا تصحيح تخزين الوسائط في HEAD. إعادة تشغيل الكود القديم
(بمسح `0..next_local_id` بدل `param_count..next_local_id`) أعادت الاختراق الوحيد حرفياً:
`borrow variable 1 read ... AFTER StorageDead(0)` حيث `0` **وسيط دالة**. عقد الكاشف
(`AO-NLL-PARAM-STORAGE-01`، `detector_nll.rs:30-33`) يعتبر `0..param_count` حيّاً طول
الجسم، فذلك الاختراق عيب مُصدِّر لا خطأ برنامج. الحكم الصادق الآن `Accept` مع محور
مغطّى بالكامل. عتبات التغطية (`assert_borrow_axis_is_complete`) لم تُخفَّف، وضابط
الكاشف الموجب (`ac_nll_storage_dead_crossing_rejects_with_concrete_evidence`) قائم.

## 6. إعادة القياس

```bash
cargo build
bash docs/compiler/phase4-baseline/gate_coverage.sh
diff docs/compiler/phase4-baseline/gate-coverage.tsv .temp/uni_parity/gate_cov/coverage.tsv
```

(من Git-Bash **دون** `source setup_env.sh` — نفس فخّ `remeasure.sh`.)

## 7. أثر هذا العمل على خطوط الأساس

- **G2**: `TABLE BYTE-IDENTICAL` — 136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 split.
- **أحكام البوابة على المدونة**: أربعة أسطر تغيّرت فقط، كلها `Reject → Unavailable`
  (فجوة دليل، exit 2 — لا قبول)؛ لا يوجد أي `Reject → Accepted`.
- **G3**: 145 MATCH / 1 MISMATCH كسابقها، والمجموع مطابق صفاً بصف للنافذة السابقة
  (`diff` فارغ)؛ المتباين الوحيد `compiler/combined.sha` المعروف.
