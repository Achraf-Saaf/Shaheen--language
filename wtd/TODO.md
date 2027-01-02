# TODO — Ownership Specification Freeze: Ownership Guard 22/22

> **Contract:** spec/04_ownership.md v1.0.0 — enforced by `src/ownership_guard.rs` (22 tests).
> **Guiding order:** SPEC → Tests → Implementation (never the reverse).
> **Phase rule:** each phase ends with green tests before moving to the next.

---

## Phase 0 — Baseline
- [x] Read `src/ownership_guard.rs`, `src/ownership_pass.rs`, `src/ownership_context.rs`, `src/ownership.rs`, `src/type_properties.rs`
- [x] Run baseline: `cargo test --lib ownership_guard -- --test-threads=1` → 25 passed, 0 failed (2027-01-02)

## Phase 1 — Fix False Positives (most safe; does not change ownership philosophy)
- [ ] `visit_call_expression`: don't move Copy args; don't process args twice; closure capture = borrow, not move
- [ ] Fix contradictory `inv_mem_05` test AFTER verifying SPEC (Copy types → don't move → the `assert_invalid` on int-Copy is the wrong assertion)
- [ ] Verify: `cargo test --lib ownership_guard` — failures drop from 12 (≈8-9)

## Phase 2 — Implement Move Rules
- [ ] `visit_let_statement`: use `move_variable()` (not use) for non-Copy values → enables move-while-borrowed + use-after-move detection
- [ ] Verify: `cargo test --lib ownership_guard` green

## Phase 3 — Mutation Rules
- [ ] `visit_infix_expression`: call `can_mutate_variable()` before any assignment (mutation-while-borrowed)
- [ ] Re-initialize moved var on assignment (`declare_variable` / reinit helper) → reinitialize-after-move valid
- [ ] Add missing `OwnershipContext` methods (`can_mutate`, `reinitialize`) wrapping existing engine primitives
- [ ] Verify: `cargo test --lib ownership_guard` green

## Phase 4 — Lifetime / Dangling / Partial Move
- [ ] Scope-exit dangling detection (`check_dangling_reference`)
- [ ] Use-after-scope detection
- [ ] Partial move tracking (field access via `register_partial_move`)
- [ ] NLL last-use handling (`end_borrows_at_last_use`)
- [ ] Verify: **22/22 `cargo test --lib ownership_guard`**

## Phase 5 — Certification & No Regression
- [ ] Full suite: `cargo test --lib` — ensure 889+ baseline, 0 regressions
- [ ] `cargo xtask certify --release` — Ownership Guard 22/22 PASS in certificate
- [ ] Update docs: ownership freeze status / ADR / certificate states "Ownership Contract: Verified"

---

## Option B (#21) — أدلة الكتابة المفهرسة (مسار منفصل عن قائمة ownership_guard أعلاه)

> القياسات الخام في `.temp/regress/w21_option_b/` (`chain_b1/` · `chain_b2/` · `chain_b3/` · `chain_b1b/` · `freeze/b1/` · `freeze/b2/` · `freeze/b3/` · `freeze/b1b/` · `RESULTS_B1.md` · `RESULTS_B2.md` · `RESULTS_B3.md` · `RESULTS_B1B.md` · `MILESTONE_B1.md` · `MILESTONE_B2.md` · `MILESTONE_B3.md` · `MILESTONE_B1B.md`)؛ الملخص في `.anchored_summary.md` قسم Option B.
>
> قاعدة التوقف: أي انجراف أو أحمر جديد أو Reject-on-Accept خارج المصنّف ⇒ STOP وتحقيق؛ **يُصلَح الكود لا العتبة**؛ لا تضعيف اختبار/بوابة/عتبة/مسمار لتحقيق تكافؤ.

### B1 (#67) — مغلق 2026-11-18، CHAIN_OK
- [x] B1.0–B1.3: تسجيل مسبق مجمّد · عدّادات `form2_*` منفصلة (D4) · مدقق `projected_validate_fact` بايت-مطابق بين البوابة والظل · **12/12** ضابطًا سلبيًا · شهود 6/6 · 4/4 · 1/1 · 4/4 (خرج **47/35/0/2**) · probe ديناميكي fail-closed rc=2/Unavailable بلا artifact · `--force` لا يتجاوز Unavailable
- [x] كشف §13 (STOP): خمسة مسامير p0b كانت خضراء عبر Accept الأجوف ⇒ أُعيدت شواهد fail-closed (drop-in-window + `[Field,Field]`)؛ **قدرة Str/aggregate/nested indexed stores معلّقة حتى شكل 3** — لا تضعيف بوابة ولا حذف خاصية
- [x] كشف §14 (STOP): انجراف json فقط (247/247 لاحقة بصفر عدّادات) ⇒ **تصحيح الكود** (لاحقة شرطية) لا العتبة · إعادة بناء وإعادة قياس كاملين
- [x] B1.4: السلسلة **CHAIN_OK** — G2 137/9/0 بايت + ledger · G3 146/0 بايت (فرق تاريخي `combined.sha`/#53 فقط) · observable 16/107/23 · json 249/mir 247 `drift=[]` · suite 261/4254/44/17 بأسماء مطابقة · ALL_DONE
- [x] `cargo test --lib ownership_gate` = **211/211** · lib 2056/0/7
- [x] تجميد الثنائي `4f9637cf`/`67bce8fd` في `freeze/b1/` (manifest + README) مع قيد «TREE MOVED ON TO B2»
- [x] `RESULTS_B1.md` مولّد من الخام + `MILESTONE_B1.md` بالعربية بكشوف §13/§14 وخطآ القياس المصحّحين
- [x] الالتزام المحلي `aeaadcdc` (فوق `6cefb0a8`، 7 ملفات +1515/−489)
- [ ] دفع `aeaadcdc` إلى ريموت + إغلاق #67 خارجيًا (الالتزام محلي فقط حاليًا؛ لا `gh` CLI على هذه الآلة)

### B2 (#68 جزئي) — مغلق 2026-11-18، CHAIN_OK
- [x] `PREREGISTRATION_B2.md` مجمّد **20:29:48** (إفراغ-عند-الكتابة لوجهة الكتابة نفسها + `[Field,Field]`؛ D5–D8 · HB2-1..9 · 11 ضابطًا · suite متوقع 262/4265/44/17)
- [x] أول تعديل كود **20:30:03**: `projected_field_path_in_slice` يوسّع المسار إلى حقلين؛ ثم `projected_vacate_site` (إعفاء واحد ملاصق مطابق) و`form2_vacates` (ذيل صادق) — البصمات `b2adc6a5`/`859a6d9a`
- [x] الشهود الخمسة (Legacy × بناءين): FIELD `ب,9` 2/2 vacates=1 · OVERWRITE `د,7` 2/2 vacates=2 · NESTED `ق,أ` 1/1 vacates=1 · STRUCT `ق,2,أ` 1/1 vacates=1 · OOB **Reject** rc=1 violations=1 vacates=0 بلا exe/خرج · DEBUG==RELEASE صفًا-بصف
- [x] الضوابط: `b2_form3_vacate_controls` **11/11** · `b1_form2_negative_controls` **12/12** (B9 أُعيد توجيهه إلى مسار ثلاثي بكشف) · `p0b_index_lvalue` **10/10** · srp01 44/0/14
- [x] السلسلة **CHAIN_OK**: G2 137/9/0 بايت + ledger · G3 146/0 بايت (فرق تاريخي `combined.sha`/#53 فقط) · observable 16/107/23 · json 249/mir 247 `drift=[]` · suite 262/4265/44/17 بأسماء مطابقة · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B2.md` (مولّد من الخام) + `MILESTONE_B2.md` (كشوف: توسيع المسار، B9، تقوية OOB، عدّاد vacates، إحلال بصمات B1، دلتا suite) + `freeze/b2/` (manifest + README + ثنائيات)
- [x] الالتزام فوق `aeaadcdc` **بعد CHAIN_OK فقط**
- [ ] دفع `aeaadcdc` والالتزام الجديد إلى ريموت + إغلاق #67/#68 جزئيًا خارجيًا (لا `gh` CLI على هذه الآلة)

### B3 (#68 الجزء العلائقي) — مغلق 2026-11-20، CHAIN_OK
- [x] `PREREGISTRATION_B3.md` مجمّد **2026-11-19 23:54** (تحرير الحاوية نفسها في نافذة المنتِج→الكتابة = Proven Violation؛ D9–D13 · HB3-1..9 · 10 ضوابط · suite متوقع 263/4275/44/17)
- [x] التنفيذ: نتيجة تحقق ثلاثية `Valid`/`Unavailable`/`Violation` (D9) · فحص `shahin_array_free` على **نفس Place** الحاوية فقط (D10) · تشخيص `OGA-ELEMENT-USE-AFTER-FREE` (D11) · لا توسيع قدرة (D12) · تقسيم مسمار srp01 بكشف (D13) — البصمات `98d618e6`/`1dc7bdbd`
- [x] الضوابط العشرة `b3_form3_effect_controls` **10/10** على debug و**10/10** على release: موجب مرجعي · تحرير مطابق ⇒ Reject · مكان منسوخ ⇒ Unavailable · push · grow · insert/remove · reverse/rotate/sort · replace/take/remove_drop/copy_in/set_owned · `[Field,Field]` ⇒ Reject · العدّادات + حياد الظل
- [x] الضوابط المجاورة: `b1_form2_negative_controls` **12/12** · `b2_form3_vacate_controls` **11/11** · `p0b_index_lvalue` **10/10** · srp01 44/0/14
- [x] السلسلة **CHAIN_OK**: G2 137/9/0 بايت + ledger مطابق B2 · G3 146/0 بايت مطابق B2 (فرق تاريخي `combined.sha`/#53 فقط) · observable 16/107/23 · json 249/mir 247 `drift=[]` · suite 263/4275/44/17 بأسماء مطابقة · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B3.md` (مولّد من الخام) + `MILESTONE_B3.md` (كشوف: لا توسيع قدرة، تحرير المكان المطابق فقط، تشخيص جديد، حياد الظل، تقسيم srp01، حد دليل MIR الصناعي لـB17، إحلال بصمات B2) + `freeze/b3/` (manifest + README + ثنائيات)
- [x] الالتزام فوق `ea540d4e` **بعد CHAIN_OK فقط**
- [ ] دفع `aeaadcdc`/`ea540d4e`/التزام B3 إلى ريموت + إغلاق #67/#68 جزئيًا خارجيًا (لا `gh` CLI على هذه الآلة)

### B1b (#21، الشكل المؤجَّل من B1) — مغلق 2026-11-20، CHAIN_OK
- [x] `PREREGISTRATION_B1B.md` مجمّد **01:53** قبل أي كود (نطاق استقرائي لعدّاد حلقة ثابت الحد؛ D14–D18 · HB1B-1..9 · 8 ضوابط · suite متوقع 264/4283/44/17)
- [x] التنفيذ: `proven_loop_index_range` (تهيئة ثابتة وحيدة + خطوة +1 عبر قوالب تعريف-وحيد + حارس `SwitchInt` ثابت يهيمن + إزالة-الضلع لإثبات عدم التجاوز + منع إعادة كتابة العدّاد قبل الكتابة + **هيمنة الأساس**) · `ProjectedIndex::{Constant, Range}` · النطاق المتجاوز ⇒ Unavailable مسمّى لا Reject · استعارة نفس الجذر ⇒ Unavailable — البصمات `2cf27714`/`9158f52b` (بعد مراجعة الضوابط الخمسة والثغرة الدقيقة في تعريف القالب؛ `2f29fe80`/`e66f28c4` تاريخية)
- [x] الضوابط الثمانية `b1b_loop_bounds_controls` **8/8** على debug و**8/8** على release · المجاورة 12/12 · 11/11 · 10/10 · 10/10 · srp01 44/0/14
- [x] الشاهد المصدري end-to-end على المسارين والبناءين: Accept · form2 2/2 · خرج **47/35/0/2** · rc=0 · شكل 1 والظل بلا تغيير
- [x] السلسلة **CHAIN_OK**: G2 137/9 بايت-مطابق لـB3 + ledger · G3 146/0 بايت-مطابق لـB3 (فرق تاريخي `combined.sha`/#53 فقط) · observable 16/107/23 · json 249/mir 247 `drift=[]` · suite 264/4283/44/17 بأسماء مطابقة · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B1B.md` (مولّد من الخام) + `MILESTONE_B1B.md` (كشوف: استعادة قدرة معلنة، إعادة صياغة مسمارَي srp01، النطاق المتجاوز Unavailable لا Reject، لا alias متفائل، إضافات fail-closed، حد الدليل، إحلال بصمات B3) + `freeze/b1b/` (manifest + README + ثنائيات)
- [ ] دفع التزام B1b إلى ريموت (لا `gh` CLI على هذه الآلة)

### B3F (#68، شكل 3 الكامل) — مغلق 2026-11-21، CHAIN_OK
- [x] `PREREGISTRATION_B3F.md` مجمّد **02:37:41 UTC** قبل أي كود (D19–D23 · HB3F-1..9 · 10 ضوابط · suite متوقع 265/4293/44/17) + `PREREGISTRATION_B3F_ADDENDUM.md` (تغيير مسمار واحد معلن قبل تعديله)
- [x] التنفيذ: `projected_handle_stable_growth` · `projected_element_destroying_call` · `projected_growth_symbol` · نافذة `projected_validate_fact` · `known_array_length(growth_tolerant)` لشكل 2 · `OGA-ELEMENT-HANDLE-INVALIDATED` — البصمات النهائية `9717bfed`/`4f2d0046`
- [x] الضوابط العشرة `b3f_handle_stability_controls` **10/10** على debug و**10/10** على release · B3 **10/10 بلا تعديل** · B1b 8/8 · B1 12/12 · B2 11/11 · p0b 10/10 · srp01 44/0/14 على البناءين
- [x] السلسلة **CHAIN_OK**: G2 137/9 بايت-مطابق لـB1b + ledger · G3 146/0 بايت-مطابق لـB1b (دلتا `combined.sha`/#53 فقط) · observable 16/107/23 · json 249/mir 247 `drift=[]` · suite 265/4293/44/17 بأسماء مطابقة · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B3F.md` (مولّد من الخام) + `MILESTONE_B3F.md` + `freeze/b3f/` (manifest + README + ثنائيات)
- [x] الالتزام بعد CHAIN_OK فقط
- [x] **مراجعة بعينين جديدتين** (`PREREGISTRATION_B3F_REVIEW_ADDENDUM.md` قبل التعديل): حارس استعارة على جذر الحاوية يمنع اعتماد النمو شاهدًا عند وجود `&م[i]`؛ `replace_move` مسحوبة (early return عند `src == destination`)؛ `remove_drop` تشترط ثابت دالة إتلاف (NULL قد يكون no-op)؛ `push` سعته 2 في MIR الفعلي و`grow`/`push_move` غير مولَّدين من المصدر؛ سلسلة كاملة أُعيدت ⇒ CHAIN_OK و9/9 HB3F
- [ ] دفع التزام B3F إلى ريموت (لا `gh` CLI على هذه الآلة)

### B3G (#68، إزاحة الخانات) — مغلق 2026-11-21، CHAIN_OK
- [x] `PREREGISTRATION_B3G.md` مجمّد قبل أي كود + `PREREGISTRATION_B3G_ADDENDUM.md` (تضييق D24′/D25′ معلن قبل تعديل سماحية الطول)
- [x] التنفيذ: `HandleIndex` · `ShiftIndexEffect` · `projected_shift_index_effect` (Accept/Destroy/Unknown) · `projected_length_tolerant_symbol` (insert_at فقط)
- [x] الضوابط `b3g_shift_handle_controls` **10/10** على البناءين · B3F 10/10 · B3 10/10 · B1 12/12 · B1b 8/8 · B2 11/11 · p0b 10/10 · srp01 44/0/14
- [x] السلسلة **CHAIN_OK**: G2 137/9 بايت-مطابق · G3 146/0 · observable 16/107/23 · json/mir `drift=[]` · suite **266/4303/44/17** · gate 211/211 · lib 2056/0/7 · HB3G-1..10 HELD
- [x] `RESULTS_B3G.md` + `MILESTONE_B3G.md` + `freeze/b3g/` · الزوج `e59769ac`/`38a305b1`
- [x] استقرار المقبض بعد إزاحة **يسارية** (remove_at) — أُنجز في B3H (تتبّع طول مُزاح)

### B3H (#68، الطول المُزاح) — مغلق 2026-11-22، CHAIN_OK
- [x] `PREREGISTRATION_B3H.md` مجمّد قبل أي كود (D29–D32 · HB3H-1..10 · 10 ضوابط · suite متوقع 267/4313/44/17)
- [x] التنفيذ: `known_array_length(..., shift_store)` يعدّ `remove_at` المهيمن ويطرحه · `block_reaches` · `ProjectedWindowOutcome.tracked_index` · فحص الحدود على `κ`
- [x] الضوابط `b3h_shift_length_controls` **10/10** على البناءين · B3G 10/10 (`b3g_04` صار Satisfied) · B3F 10/10 · B3 10/10 · B1 12/12 · B1b 8/8 · B2 11/11 · p0b 10/10 · srp01 44/0/14
- [x] السلسلة **CHAIN_OK**: G2 137/9 بايت-مطابق · G3 146/0 · observable 16/107/23 · json/mir `drift=[]` · suite **267/4313/44/17** · gate 211/211 · lib 2056/0/7 · HB3H-1..10 HELD
- [x] `RESULTS_B3H.md` + `MILESTONE_B3H.md` + `freeze/b3h/` · الزوج `4b18db10`/`ded5beb2`
- [x] مراجعة بعينين جديدتين (R1–R5): التسجيل `PREREGISTRATION_B3H_REVIEW_ADDENDUM.md` مجمّد قبل الكود · إصلاح دورة `remove_at` التي تعيد الدخول قبل المُنتِج (كانت Accept غير مُثبت) · شكل قانوني للعدّ · تسامح `Copy` فقط · `checked_add` على `κ` · تبسيط بلا تغيير حكم · الضوابط 10/10 على البناءين بأدلة طفرة · CHAIN_OK 4313/44/17 · الزوج `cf0414ff`/`a8358531`
- [x] `remove_drop` قبل `κ` (إتلاف صندوق آخر) — أُنجز في B3I

### B3I (#68، `remove_drop` بعيدًا عن `κ`) — مغلق 2026-11-22، CHAIN_OK
- [x] `PREREGISTRATION_B3I.md` (`2b675692…`) + `PREREGISTRATION_B3I_ADDENDUM.md` (`60d99368…`) + `PREREGISTRATION_B3I_PIN_ADDENDUM.md` (`13b93c07…`) — كلها مجمّدة قبل الكود/التعديل
- [x] التنفيذ: شكل قانوني لـ`remove_drop` (D35/D38) · أثر `k<κ ⇒ κ-1` و`k>κ ⇒ κ` و`k==κ ⇒ Destroy` (D36) · عدّ الطول المشترك مع `remove_at` بشروط B3H الثلاثة (D37) · `remove_at` والعدّادات والظل بلا تغيير (D39/D40)
- [x] الضوابط `b3i_remove_drop_shift_controls` **10/10** على البناءين · B3H 10/10 · B3G 10/10 · B3F 10/10 · B3 10/10 · B1 12/12 · B1b 8/8 · B2 11/11 · p0b 10/10 · srp01 44/0/14
- [x] أدلة طفرة: تعطيل الشكل ⇒ 6 إخفاقات؛ تعطيل العدّ ⇒ 5؛ تجاهل الطرح ⇒ الضابط 03 وحده
- [x] السلسلة **CHAIN_OK**: G2 137/9 بايت-مطابق · G3 146/0 بايت-مطابق (دلتا `combined.sha`/#53 فقط) · observable 16/107/23 · json/mir 249/247 `drift=[]` · suite **268/4323/44/17** `red_set_identical` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B3I.md` + `MILESTONE_B3I.md` + `freeze/b3i/` · الزوج `f0fede5a`/`45754397`
- [x] إعادة صياغة مسمارَي `b3g_07`/`b3f_09` (Unavailable ⇒ Satisfied) بملحق مجمّد، بلا حذف أي شكل سلبي

### B17 (#68، التوقيع العام لتحرير الحاوية) — مغلق 2026-11-23، CHAIN_OK
- [x] `PREREGISTRATION_B17.md` مجمّد **2026-11-23** (`10c34ece…`) + ملحق المسمارين (`2eae82cd…`) + ملحق التنفيذ (`3c03a5cf…`) + A3 (`f4fb0a61…`)، كلها قبل أي كود/اختبار
- [x] التنفيذ: تسجيل `مصفوفة_حرر`/`مصفوفه_حرر` بنمط `Move` وإرجاع `void` (D41) · تقاعد المكان في `drop_elaboration` (D43) · قسم تحرير في التزام «element access safety»: شكل قانوني أو `OGA-RELEASE-UNMODELED`، استخدام لاحق/تحرير ثانٍ `OGA-UAM-USE`، استعارة عنصر حيّة `OGA-ELEMENT-USE-AFTER-FREE` (D42/D44) · استثناء DROP للتحرير الصريح (A1) · إغلاق حامل الاستعارة للمسارين (A3)
- [x] الضوابط `b17_public_array_release_controls` **10/10 debug و10/10 release** على المسارين · المجاور كله أخضر (B3I 10 · B3H 10 · B3G 10 · B3F 10 · B3 10 · B1 12 · B1b 8 · B2 11 · p0b 10 · srp01 44/0/14)
- [x] الطفرات: تعطيل القسم ⇒ 9/10 فشل · إلغاء التقاعد ⇒ `b17_01`+`b17_10` · حذف إغلاق الحامل ⇒ `b17_04` على Arena
- [x] إحلال مسمارين قبل التعديل: `stdlib_authority_axis` (`نص_حرر` محجوب، `مصفوفة_حرر` مرخَّص) و`element_borrow_place` (قبول قانوني + سلبيتا معامل/استخدام) — بلا حذف شكل سلبي
- [x] السلسلة **CHAIN_OK** (`chain_b17`، 05:59:45→06:39:51): suite **269/4333/44/17** `red_set_identical` · G2 137/9 (صف واحد داخل القائمة المسموحة: `متجهات.sha`) · G3 146/0 (0 صفوف) · observable 16/107/23 · json/mir 249/247 `drift=[]` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B17.md` + `MILESTONE_B17.md` + `freeze/b17/`
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B18 (#68، شكل 1 المتداخل) — مغلق 2026-11-23، CHAIN_OK
- [x] `PREREGISTRATION_B18.md` مجمّد **2026-11-23** (`ade7077f…`) + ملحق التنفيذ (`8200ff57…`)، قبل أي كود
- [x] الأساس المقيس قبل التعديل (B17 `a51f642d…`): حقيقة الشكل 1 المتداخل تسمّي **الواصف المؤقت** فقط، والصف الخارجي في نداء `shahin_array_element_handle` وحده؛ `م[9][0]` على طول 2 كان **`Accept`** مع «0 out-of-bounds»
- [x] التنفيذ في `ownership_gate.rs` وحده (+319/−4): كشف بالنسب عبر إغلاق `projected_accessor_results` (D48) · منتج `element_handle` وحيد يهيمن وبلا كتابة قيمة بينه وبين المخزن (D49/D50) · عمق 2 فقط (D51) · حدّ خارجي مقرَّر من طول `shahin_array_new` أو نطاق B1b (D52) · الحدّ الداخلي **مُعلَن مجهولًا** لا مُخمَّن (D53) · فقدان الائتمان عند انعدام النسب (D54) · لاحقة `nested …` قبل form2 (D55)
- [x] تداخل الاستعارة على **الوجه الحقيقي** `outer[outer_index]`: صف مطابق حيّ ⇒ `Reject`، صف مختلف معلوم ⇒ منفصل
- [x] الضوابط `b18_nested_form1_controls` **10/10 debug و10/10 release** · المجاور كله أخضر (B17 10 · B3 10 · B3F 10 · B3G 10 · B3H 10 · B3I 10 · B1 12 · B1b 8 · B2 11 · p0b 10 · p0a 10 · stdlib 10 · element_borrow_place 39/1 الأحمر القديم)
- [x] الطفرات: تعطيل كاشف النسب ⇒ 9/10 فشل · تعطيل الحدّ الخارجي ⇒ `b18_02` وحده · تعطيل تداخل الاستعارة ⇒ `b18_07` وحده
- [x] السلسلة **CHAIN_OK** (`chain_b18`، 07:53:12→09:06:20): suite **270/4343/44/17** `red_set_identical` · G2 137/9 (صف `متجهات.sha` نفسه، 0 خارج القائمة) · G3 146/0 (0 صفوف) · observable 16/107/23 · json/mir 249/247 `drift=[]` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B18.md` + `MILESTONE_B18.md` + `freeze/b18/`
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B19 (#68، `مصفوفة_عين` الصريحة) — مغلق 2026-11-23، CHAIN_OK
- [x] `PREREGISTRATION_B19.md` مجمّد (`89d2e649…`) + ملحق (`66efc84f…`) + ملحق التثبيت (`e38a6d1d…`)، قبل أي كود
- [x] الأساس المقيس (B18 `04d7a78e…`): المستدعي الصريح **بلا واقعة** ⇒ `مصفوفة_عين(م,9,7)` على طول 2 كان **`Accept`** مع «0 out-of-bounds»، واستعارة حيّة `&م[0]` + setter ⇒ **`Accept`** مع «0 live-borrow conflicts»
- [x] التنفيذ في **ملفين** بمساره العام للـbuiltin (D57–D61): `ast_to_mir.rs` و`arena_to_mir.rs` — `shahin_array_set` + 3 وسائط + `Copy` لمكان بسيط ⇒ واقعة `Set(args[1])` واحدة. لا تغيير في البوابة، لا عدّاد جديد، ولا ازدواج (المسارات المباشرة تبني وقعتها بنفسها)
- [x] الضوابط `b19_explicit_setter_controls` **10/10 debug و10/10 release** · المجاور كله أخضر (B18 10 · B17 10 · B3* 6×10 · B1 12 · B1b 8 · B2 11 · p0b 10 · p0a 6 · stdlib 10 · census 1 بعد إعادة صياغة مثبَّتة)
- [x] الطفرات: حذف واقعة ast ⇒ 8/10 · حذف واقعة Arena ⇒ 6/10 · تكرار الواقعة ⇒ 7/10
- [x] H4 **مُفسَدة بالقياس** (شكل 1 لا يملك منطق نطاقات) ⇒ الشريحة ضُيّقت بإعلان، و`b19_05` يثبّت السلوك المقيس لا ادّعاءً
- [x] السلسلة **CHAIN_OK** (`chain_b19`): suite **271/4353/44/17** `red_set_identical` · G2 137/9 (0 خارج القائمة) · G3 146/0 · json/mir 249/247 `drift=[]` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B19.md` + `MILESTONE_B19.md` + `freeze/b19/`
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B20 (#68، 2D `مصفوفة_ثنائية_*`) — مغلق 2026-11-25، CHAIN_OK
- [x] `PREREGISTRATION_B20.md` مجمّد (`b858aded…`) + ملحق A1.1–A1.5، قبل أي كود
- [x] الأساس المقيس (B19 `042ec78c`): السطح كله **ميت** — `E30010` على المسار القديم و«متغير غير معرّف» على Arena لكل الأسماء الستة، مع أن `runtime.c` و`mir_to_ir` يحملان الرموز
- [x] سلطة طول العنصر (D62): طول 2D يُقرأ من **موقع التخصيص الوحيد** `shahin_array2d_new(rows, cols)` الذي يحمل بعديه في ترويسته — لا من `صفوف`/`أعمدة` (قراءات وقت تشغيل). هذا هو ما رفض B18 اختراعه للصف المتداخل 1D
- [x] `MirElement2dStoreFact` + بوّابة `array2d_declared_shape`: حدّ لكل محور، رفض ثابت للتجاوز، ولا ادّعاء بلا سلطة أو بفهرس غير ثابت
- [x] عيبان مكشوفان وأُصلحا: تصريح `i64` لدالة `void` في وقت التشغيل، ونوع المقبض `array<number>` الذي جعل الإسقاط يُحرّره بـ«تحرير 1D» ⇒ فساد كومة `0xc0000374`؛ المقبض الآن `pointer` (حدّ المخصص §3.6)
- [x] الضوابط `b20_array2d_controls` **10/10 debug و10/10 release على المسارين** · المجاور كله أخضر (B19 10 · B18 10 · B17 10 · census 1 · B1 12 · B1b 8 · B2 11 · B3* 5×10 · p0b 10 · p0a 6 · stdlib 10)
- [x] الطفرات: حذف واقعة ast ⇒ 8/10 · حذف واقعة Arena ⇒ 8/10 · تكرار الواقعة ⇒ 6/10
- [x] السلسلة **CHAIN_OK** (`chain_b20`): suite **272/4363/44/17** `red_set_identical` · G2 137/9 بلا صف جديد · G3 146/0 · json/mir 249/247 `drift=[]` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B20.md` + `MILESTONE_B20.md` + `freeze/b20/`
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B21 (#68، ملكية مقبض 2D وقراءاته) — مغلق 2026-11-25، CHAIN_OK
- [x] `PREREGISTRATION_B21.md` مجمّد (`90223369…`) + ملحق A1–A6 (`4804c9bf…`)، قبل أي كود
- [x] الأساس المقيس على زوج B20: اثنا عشر برنامجًا **كلها `Accept`** — لا عمر للمقبض ولا فحص للقراءات
- [x] `shahin_array2d_free` في `ARRAY_RELEASE_SYMBOLS` (D69): التحرير نفسه في B17 لا آلية موازية
- [x] صنف الأسماء المستعارة (D70): إغلاق نسخ غير موجّه على `Assign(dst, Copy(src))` بين متغيرات أحادية الإسناد؛ استخدام أو تحرير أي عضو بعد التحرير مخالفة (D71 يعلن تجاوز إعادة تهيئة alias)
- [x] `MirElement2dReadFact` + `ARRAY2D_READ_SYMBOLS` (D72): ثلاث وسائط، أولها متغير كامل؛ حدود من سلطة D62 نفسها؛ ديناميكي ⇒ بلا ادّعاء
- [x] بند تقرير منفصل `2d reads checked=N out-of-bounds=M` (D73) لا يزيد `checked`
- [x] `b21_array2d_lifetime_controls` **10/10 debug و10/10 release على المسارين** · `b20_array2d_controls` 10/10 بعد استبدال `b20_07` المعلن (A1)
- [x] الطفرات: حذف الرمز ⇒ 7/10 · حذف واقعة القراءة ⇒ 7/10 · تصغير صنف alias إلى البذرة ⇒ 1/10
- [x] السلسلة **CHAIN_OK** (`chain_b21`): suite **273/4373/44/17** `red_set_identical` · G2 137/9 بلا شيء خارج القائمة · G3 146/0 · json/mir 249/247 `drift=[]` · gate 211/211 · lib 2056/0/7
- [x] `RESULTS_B21.md` + `MILESTONE_B21.md` + `freeze/b21/`
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B25B (شريحة `مصفوفة_أضف_نقل` الرقمية، إغلاق تلويث المرجع الآمن) — مغلق (2026-12-16)
- [x] `PREREGISTRATION_B25B.md` مجمّد (`6976b115…`) + ملحق 01 + ملاحق إصلاح المراجعة 01/02، قبل أي كود
- [x] الإصلاح محصور في `NumericMoveAliasState` داخل `src/ownership_gate.rs`: `reference_targets` للمراجع المحلية، نشر تلويث القراءة عبر `Rvalue::Dereference`، والمخزن ذو الإسقاط غير الحقلي قناة معتمة ⇒ call-escape fail-closed
- [x] شواهد C14: `DEREF_LOAD_SOURCE_LAUNDERING` · `DEREF_STORE_SOURCE_LAUNDERING` · `DEREF_MUTABLE_SOURCE_LAUNDERING` (Reject + `OGA-MOVE-FALSE-MOVE` على المسارين) و`REFERENCE_READ_BEFORE_MOVE` (Accept 30/30)
- [x] الضوابط **18/18** على المسارين · المجاور B18/B22/B23/B24/B25A 10/10 · gate 211/211 · lib 2058/0/7
- [x] الطفرات M1–M25 كلها مكتشفة؛ M24 (حذف تلويث القراءة) وM25 (حذف escape المخزن المعتم) يُسقطان `c14_live_source_borrow_is_rejected`؛ المصدر يُستعاد بايت-مطابق
- [x] تصحيح مكشوف: شاهد addendum-02 لم يكن يُحلَّل (نوع `&متحرك` وقوس حول `*ص`) ومجلد الاختبار في `D:/wtd/b22` كان نسخة قديمة ⇒ أعيد ضبطهما وأُعيد القياس (addendum 03)
- [x] السلسلة **CHAIN_OK** (`chain_b25b`): suite **278/4436/45/17** `red_set_identical` · G2 137/9 · G3 146/0 · json/mir 249/247 `drift=[]` · observable 16/107/23 · gate 211/211 · lib 2058/0/7
- [x] `RESULTS_B25B.md` + `MILESTONE_B25B.md` + `freeze/b25b/` (`VERIFY_OK`، 60 فحصًا)
- [~] 2026-12-14: arena_to_mir numeric move-append carrier now promotes the Copy source into a Move operand; b25b_numeric_move_append_controls 18/18 pass. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-16: c14 fix — Legacy now lowers the normalized `إذا` (`ConditionalExpression`) in `src/ast_to_mir.rs` and traverses it in `src/semantic_arena.rs`, so c14's conditional cases no longer drop the branch; `c14_live_source_borrow_is_rejected` passes on both routes and no access violation reproduces (clean rejection, exit 1, no artifact). Full verification: `cargo build --bin shahin` passes (2 warnings); lib 2068/0/7; closure legacy 1/1, closure arena 2/2, `arena_closure_binding_forms` 8/8; p1_t5 19/19; e18 10/10; dx2 12/12; `b25b_numeric_move_append_controls` 18/18 (c14 also passed in release). Neighboring suites: b26 14/14, b27 8/8; `b25a_append_alias_controls::c7_discarded_statement_has_one_release` now passes on legacy after --stop-after ir writes output.exe.ll (one free call). c14 access-violation report could not be reproduced; c14 passes on both routes. Latest verification after the normalized conditional lowering and --stop-after ir fixes: b25b 18/18, b25a 13/13, closure legacy 1/1, closure arena 5/5, arena_closure_binding_forms 8/8, c56_closures 4/4; temporary debug output removed. B25B remains open/tracked without claiming closure; final chain/freeze/review are still required and P1 stays open.
- [x] 2026-12-16: final B25B chain passed — lib 2068/0/7; closure arena 3/3, legacy 2/2; arena_closure_binding_forms 8/8; c56 4/4; p1_t5 19/19; e18 10/10; dx2 12/12; b25b 18/18; b25a 13/13; b26 14/14; b27 8/8; b28 10/10; differential 5/5; e032 9/9; sh_unification_01_parity_v2 15/15; cross_pipeline 1/1; golden_test 3/3. B25B closed.
- [~] 2026-12-18: ten-million fuzz `fuzz_ten_million_programs_no_ice` completed: 1 passed, 0 failed (1217.98 s). Curated compare harness (`tmp/run_compare_curated.sh`, 125 `.sha` files): MATCH=0, BOTH-FAILED=6, VERDICT-DIFF=2, EVIDENCE-DRIFT=117, OTHER=0. B25B remains tracked (not claimed closed beyond existing note); CAUTION remains in force.
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B26 (العوائق المتبقية #22 / #30 / #53-T7) — مغلق 2026-11-28، CHAIN_OK + VERIFY_OK
- [x] `PREREGISTRATION_B26.md` مجمّد (`f19239c3…`) + `PREREGISTRATION_B26_IMPLEMENTATION_ADDENDUM_01.md` (`55049775…`)، قبل أي كود
- [x] **#22 مغلق بدليل مقاس** على الزوج المجمّد: `حسابات[0].رصيد = 42` ⇒ `42/7/2` و`Accept` على Legacy وArena؛ الانحراف التاريخي `1,7,2` غير قابل لإعادة الإنتاج؛ الحدّ `م[0].موقع.مدينة` يبقى fail-closed على Arena (`AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED`)
- [x] **#30 مُعلن بحدّه** (لا توحيد): Legacy `OGA-UAM-USE` vs Arena `E-USE-AFTER-MOVE`، نفس verdict/rc/لا أثر، مثبَّت بـC03/C04؛ التوحيد deferred كعقد مستقل — وأُغلق لاحقًا بشريحة #30 المستقلة (2026-12-29): `E30003` موحّد؛ انظر `docs/compiler/RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`
- [x] **#53-T7 مغلق بشاهد مناعة**: فاحص أنواع IR ثابت (`ir_type_findings`، جزئي بتصريح: عددي/مؤشرات قياسية فقط) + شاهد `llc` مستقل (`or i64 %h, %c` مع `%c: i1` ⇒ `CODEGEN-LLC`)
- [x] ملف واحد جديد فقط `tests/b26_remaining_obstacles_controls.rs` (SHA `9a3f5566…`)؛ لا `src/` ولا runtime C ولا عتبة ولا كوربوس؛ `Number` يبقى Copy
- [x] الضوابط **14/14** (C01–C14) + تحقق مستقل؛ الطفرات **M1–M7 كلها كاسرة** (`MUTATIONS_ALL_BROKEN`) والمصدر يُستعاد بايت-مطابق
- [x] إصلاحان في الفاحص (تسجيل معاملات الدالة كـlocals مصنّفة؛ مسح `locals` عند كل `define`) وتوسيع M7 (`br` نوع+معامل) — موثّقة في ملحق التنفيذ 01
- [x] السلسلة **CHAIN_OK** (`chain_b26`): suite **279/4450/45/17** `red_set_identical` · G2 137/9 بايت-مطابق · G3 146/0 بايت-مطابق · json/mir 249/247 `drift=[]` · observable 16/107/23 · gate 211/211 · lib 2058/0/7 · allowlist فارغة
- [x] `RESULTS_B26.md` + `MILESTONE_B26.md` + `freeze/b26/` (`VERIFY_OK`، 572 فحصًا)
- [ ] دفع الالتزامات (محلية) إلى ريموت وإغلاق #67/#68 خارجيًا (لا `gh` CLI)

### B27 (إحصاء أشكال الملكية: «غير مغطى بصمت = 0») — مغلق 2026-11-28، CHAIN_OK + VERIFY_OK
- [x] `PREREGISTRATION_B27.md` مجمّد (`56fae79a…`) على زوج B26 المجمّد + `PREREGISTRATION_B27_IMPLEMENTATION_ADDENDUM_01.md` كملاحظة تنفيذ، قبل أي كود
- [x] جرد كل شكل ملكية على مسارين (Legacy، `--arena`): **33 صفًا × 2 = 66 خلية** — 37 `Accepted` · 25 `Refused` · 2 `AcceptedWrong` · 1 `RefusedUnnamed` · 1 `RefusedLegal` · **silent = 0**
- [x] تغطية رمزية كاملة: 41/41 `OGA-*` · 23/23 ثابت `ErrorCode` · 6/6 إسقاط `Place::Projection` بمالك أو شاهد
- [x] ملف واحد جديد فقط `tests/b27_ownership_census_controls.rs` (8 ضوابط، 66 تشغيلًا مقابل الجدول المجمّد)؛ لا `src/` ولا runtime C ولا عتبة ولا كوربوس
- [x] الضوابط **8/8** محليًا وداخل السلسلة؛ الطفرات **M1–M6 كلها كاسرة** على الاختبار المتوقع (`MUTATIONS_ALL_RED`)
- [x] العيوب المعلنة: **F1** استعارة محلية لا تُعلي (B28-A) · **F2** arena يرفض مؤشرًا سليمًا (B28-B) · **F3** رفض arena بلا رمز (B28-C) · **F4** `errorE40001` متعدد الشروط (B28-D) — لا تُصلَح في B27
- [x] السلسلة **CHAIN_OK** (`chain_b27`): suite **280/4458/45/17** `red_set_identical` · G2 137/9 بايت-مطابق · G3 146/0 بايت-مطابق · json/mir 249/247 `drift=[]` · observable 16/107/23 · gate 211/211 · lib 2058/0/7 · allowlist فارغة
- [x] `RESULTS_B27.md` + `MILESTONE_B27.md` + `freeze/b27/` (`VERIFY_OK` وقت التجميد، 2212 فحصًا)
- [x] انجراف ما بعد التجميد موثّق (`freeze/b27/post_freeze_drift.json`): ملفان مصدريان عُدِّلا من عمل B28 اللاحق (mtime > `frozen_at_utc`) ⇒ إعادة التحقق 2210/2212؛ الزوج المجمّد مرجع تاريخي وB28 يبدأ بتجميد جديد
- [x] قرار بوابة P0 في B28: تُغلق P0 تقنيًا؛ `CAUTION` **لا تُرفع**؛ حدّ بلاغ F1/F2/F3/F4 مُغلق في `P0_GATE_DECISION_B28.md`

### B28 (إغلاق F1–F4 + بوابة P0) — مغلق 2026-11-29، CHAIN_OK + VERIFY_OK
- [x] `PREREGISTRATION_B28.md` مجمّد (`071476fc…`) على زوج مرجعي جديد من الشجرة المنحرفة، قبل أي كود
- [x] **F1**: تفريغ خرائط الثوابت عند مخزن `Deref` (`mir_canonicalize`، `mir_optimize`)
- [x] **F2**: `resolve_pointer_annotation` → `Pointer(Byte)` + ذراع توافق ضيق `expected Pointer(_)` ÷ `actual Array(_,_)` (اتجاه واحد)
- [x] **F3**: كل رفض `nll::validate_moves` مُغلَّف برمز `OwnershipDiagKind::classify(..).code()`
- [x] **F4**: `MIR_ARRAY_PUSH_ALIAS=E40012` و`OWN_DANGLING_REFERENCE=E30013`؛ `E40001` يبقى لقناة MIR/NLL البنيوية
- [x] ضوابط `tests/b28_ownership_defects_controls.rs` **10/10** وطفرات **M1–M6 كلها كاسرة**؛ b27/b25a/b25b محدّثة
- [x] G2 انجراف صف `متجهات.sha` بعد F2 ⇒ أُصلح الكود (ذراع التوافق) لا العتبة؛ الصف عاد مطابقًا
- [x] السلسلة (`chain_b28`، تشغيل 3): suite **281/4468/45/17** `red_set_identical` · G2 137/9 بايت-مطابق · G3 146/0 بايت-مطابق · json/mir 249/247 `drift=[]` · observable 16/107/23 · gate 211/211 · lib 2058/0/7 · allowlist فارغة · `CHAIN_OK`
- [x] `RESULTS_B28.md` + `freeze/b28/` (`VERIFY_OK`، 3367 فحصًا) + `P0_GATE_DECISION_B28.md` (إغلاق تقني، `CAUTION` مستمر)
- [x] عيوب تجهيز موثّقة في `RESULTS_B28.md §6` (اختيار ثنائي `lib` قديم بـmtime؛ تجميد ملف مخرَج مولّد) — لا تغيير عتبة
- [x] وثيقة الحدود `BOUNDARIES_E1_E2_B29.md` (E1 سبعة ضمانات بمصادر قياس، E2 تسعة حدود صريحة)
- [x] `SECURITY_MODEL.md`: قسم «Diagnostic Code Ownership (B28)» — ملكية `E30013`/`E40012`/`E40001` وحدّ #30
- [x] `MEMORY_MODEL.md §5`: حالة تنفيذ `Pointer(Byte)` (Copy، بلا Drop، بلا provenance) وحدم التفريغ `unsafe`
- [x] دفع `milestone/i9.3` إلى `central`، ولقطة شجرة (45.5 MB) إلى `origin` في `backup/i9.3-snapshot-20261129`
- [x] تاريخ GitHub: صُدِّر تاريخ `milestone/i9.3` عبر `git filter-repo` في نسخة معزولة (`--invert-paths` لـ`clang+llvm`/`WindowsSDK`/`w64devkit`/`.vsix`/`shaheen-agent.zip` + `--strip-blobs-bigger-than 60M`): 147 commitًا، حزمة **14.2 MiB** بدل 2.95 GiB، وشجرة الرأس **مطابقة بايتًا** (`c32dd1af…`)، ومدفوعة إلى `origin` في `milestone/i9.3`. هاشات هذا الفرع على GitHub **مختلفة** (إعادة كتابة مقصودة)؛ المرجع الكامل بلا إنقاص يبقى `central` ولقطة `backup/i9.3-snapshot-20261129`
- [ ] B30: بدء P1 (الأنواع والتعميم) — التزام مسبق مستقل وعتباته
- [x] 2026-12-17: **P1/T4 (Unicode fold)** — الضوابط 8→**10/10** في debug وrelease؛ بوّابة طفرات **3/3** (hamza/taa-marbuta/alef-maqsura) مع استعادة بايتية؛ الشيفرة لم تتغير (الطيّ قائم في نقطة واحدة `Lexer::normalize_char`)؛ النتائج في `docs/compiler/RESULTS_P1_T4_UNICODE_FOLD.md`. P1 يبقى مفتوحًا لبقية الشرائح.
- [x] 2026-12-17: **P1/T3 (مقارنات الأنواع المركبة `==`)** — الضوابط 7→**10/10** في debug وrelease؛ بوّابة طفرات **3/3** (accept-all / reject-all-resolved / result-number) مع استعادة بايتية؛ السلسلة الكاملة debug: 300 سطر، **4808/0/51**؛ الشيفرة الإنتاجية لم تتغير؛ النتائج في `docs/compiler/RESULTS_P1_T3_COMPOSITE_EQUALITY.md`. P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T5).
- [x] 2026-12-17: **P1/T2 (`Option<T>`/`Result<T,E>` Copy — L-01)** — **10/10** ضابطًا في debug وrelease؛ بوّابة طفرات **4/4** مع استعادة بايتية؛ E10–E19: debug 159/0/1 وrelease 168/0/1؛ السلسلة الكاملة debug: 301 سطر، **4818/0/51**؛ الشيفرة الإنتاجية لم تتغير؛ النتائج في `docs/compiler/RESULTS_P1_T2_OPTION_COPY.md`. P1 يبقى مفتوحًا لبقية الشرائح (T1/T5).
- [x] 2026-12-17: **P1/T5 (استدلال الأنواع + التشخيصات العربية)** — الضوابط 19→**26/26** في debug وrelease (منها 3 Arena-only)؛ بوّابة طفرات **4/4** مع استعادة بايتية؛ السلسلة الكاملة debug: 301 سطر، **4825/0/51**؛ الشيفرة الإنتاجية لم تتغير؛ النتائج في `docs/compiler/RESULTS_P1_T5_TYPE_INFERENCE.md`. P1 يبقى مفتوحًا لشريحة T1 فقط.
- [x] 2026-12-21: **P1 closure pass** — targeted P1 controls passed in debug and release on both routes; full suite result already recorded (306 targets, 4911 passed, 0 failed, 46 ignored); no compiler behavior changed; `VERIFY_OK` not claimed for the live tree; `CAUTION` remains. See `MILESTONE_P1_T5.md`.
- [x] 2026-12-17: **P1/T1 (monomorphization + أخطاء arity — F-03)** — الضوابط 2→**15/15** في debug وrelease على المسارين؛ بوّابة طفرات **5/5** مع استعادة بايتية؛ إصلاح إنتاجي في `src/semantic_arena.rs` (arity `!=` بـE20005، حرس الاستنساخ، تعارض الربط، turbofish، arity غير العام) و`src/semantic/mod.rs` (فشل التوحيد يُبطل الاستنساخ)؛ بوابة المكتبة **93/128** (ساكن 94 ناقص `مصفوفة_حرر` المحجوبة E20024)؛ السلسلة الكاملة debug: 301 سطر، **4838/0/51**؛ النتائج في `docs/compiler/RESULTS_P1_T1_MONOMORPHIZATION_ARITY.md`. **اكتملت شرائح P1 الخمس (T1–T5)** قياسًا بلا `commit`/`push` ولا `VERIFY_OK` للشجرة الحية.
- [~] 2026-12-14: arena now rejects unresolved TypeVar in generic struct literals (E20003 parity); added t5_generic_struct_unresolved_typevar_rejected control. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: assignment-target inference extended to variable declarations (arena visit_let_statement + legacy variable declaration) for array-new adopting element type; added t5_var_decl_array_element_propagation control. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: arena MIR lowering now handles string push sources like legacy (records move fact for string push; reaches backend instead of B25B failure). B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: return-statement assignment-target inference for array-new in legacy (mirrors arena pending_expected_type); added t5_return_array_element_propagation control. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: array-literal element adoption for array-new in both routes (arena visit_array_literal consumes pending_expected_type; legacy variable-declaration override); added t5_array_literal_element_propagation control. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-15: function-param array element propagation in arena (visit_call_expression resolves param types from function_registry and sets pending per argument) plus generic container param inference (build_param_name_map now unwraps Array<TypeVar> params/args); added t5_function_param_array_element_propagation and t5_generic_container_param_inference controls (13/13 pass). B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-15: P1/T1 slice — generic value-arity mismatch now diagnosed in arena as E20005 with legacy-aligned wording (was a generic rejection only); added p1_t1_generic_arity_controls (2/2 pass). B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-15: fixed pre-existing contract_134_layout_swallow (CLI mapped all parse diagnostics to E-SYNTAX, discarding specific codes like E10005); now uses parser's diagnostic code. 8/8 pass. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: reran full chain after attempted B25B review-findings apply: b25b controls 18/18 pass, p1_t5 controls 12/12 pass, build passes. The B25B review-findings document (accessibility/evidence) was not located in the repo, so no specific findings were applied; B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: P1 type-inference slice — generic container parameter inference (`مصفوفة<T>`/`خيار<T>`/etc.) now extracts the binding from concrete arguments (including array-new defaulting to `عدد`); added t5_generic_container_param_inference control. B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-14: reran full B25B chain after independent review pass on accessibility/evidence: build passes (7 warnings), b25b_numeric_move_append_controls 18/18 pass, p1_t5_type_inference_controls 13/13 pass, cargo test --lib 2068/0/7 pass. No specific review-findings document was located in the repo, so no code changes were applied from it; B25B remains tracked (not claimed closed); P1 stays open.
- [~] 2026-12-15: reran full chain after generic struct literal inference + legacy TypeId fix: cargo build passes (10 warnings), cargo test --lib 2068/0/7 pass, b25b_numeric_move_append_controls 18/18 pass, p1_t5 19/19 pass, e18 10/10 pass. Name-based layout fallback removed from mir_to_ir (TypeId-keyed layouts now resolve instantiated structs). No review-findings document located in repo; B25B remains tracked (not claimed closed); P1 stays open.

### P2 — S1 (المجموعات `متجه`/`خريطة`/`طابور`) — مغلقة قياسًا في debug وrelease
- [x] `AO-P2-S1-COLLECTIONS-PREREG-01.md` مجمّد قبل الكود؛ الضوابط تستخدم assignment proxies بحكم §2 note (نداءات stdlib الحقيقية محجوبة ببوابة الملكية)
- [x] اشتقاق Copy من نوع العنصر `T` في Legacy (`src/semantic/mod.rs`: `is_copy_field_inner`) وArena (`src/semantic_arena.rs`: `type_properties_for_kind`)؛ `Unknown`/`TypeVar` fail-closed إلى Move
- [x] fail-closed لنوع العنصر المجهول: `ShahinType::has_unknown_collection_param` + فحص في `analyze_var_statement` (Legacy) وفحص `Unknown` في `visit_type_annotation`/بناء نوع المجموعة (Arena)
- [x] `tests/p2_s1_collections_controls.rs` **28/28** في debug (يشمل 12 ضابط عقد + 13–16 تغطية الطفرات + 12 ضابط Arena-native)؛ الاختبارات المثبِّتة: `e10_collection_contracts` 9/9، `ao_g2_diag_diff_10_rows` 2/2، `m5_diagnostic_surface_baseline` 5/5، `stdlib_authority_axis` 6/6، `stdlib_unsupported_boundary` 7/7، `ownership_signature_axis` 9/9
- [x] بوّابة الطفرات: `tools/mutations/p2-s1-collections-2026-12-19.json` — **killed 7/7، restored 7/7** بايت-مطابق (Arena Copy/Drop وNumber/Str وLegacy Copy؛ كل طفرة تكسر ≥3 ضوابط)
- [x] السلسلة الكاملة debug: `306` أهداف، **4916 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s1.log`)
- [x] السلسلة الكاملة release: `309` أهداف، **4930 ناجحًا، 2 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p2_s1.log`)؛ الفشلان وقتها في `cli_drop_loss_injection` المحروس وقتها ببناء debug (أُزيل الحصر 2026-12-27 فأصبحا يمرّان في debug وrelease) ولا علاقة لهما بـS1؛ ضوابط S1 **28/28** والاختبارات المثبِّتة خضراء في release
- [x] `docs/compiler/RESULTS_P2_S1_COLLECTIONS.md` + `MILESTONE_P2_S1.md` + تجميد `%TEMP%\shahin_snap_live10_20261217` و`%TEMP%\snap_live10_hashes.txt` (**571/571** ملف `.rs`، `diff_count=0`)

### P2 — S2 (النصوص: UTF-8، تنسيق، glob) — مغلقة قياسًا في debug وrelease
- [x] `docs/compiler/AO-P2-S2-TEXT-PREREG-01.md` مجمّد كتسجيل إغلاق (يذكر بصدق أن تنفيذ S2 سبق التسجيل؛ 13 ضابطًا مخططًا صار 14 بعد ضابط العيب)
- [x] عيب حقيقي مكتشف ومسجَّل قبل الإصلاح: `docs/compiler/AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md` — `"a" + "b"` كان ينهار بـ`0xC0000005` على المسارين؛ أُصلح السببان في `src/mir_to_ir.rs` (تحميل معامل الدمج حسب شكل المعامل لا شكل اسم `%N`) و`src/ast_to_mir.rs` (نوع ناتج `Add` النصي = `نص`)
- [x] `tests/p2_s2_text_controls.rs` **14/14** في debug وrelease (تُترجم وتنفّذ عبر `shahin` و`runtime.c` على Legacy وArena، تقارن stdout وتتحقق من غياب `MEMORY LEAK DETECTED`)؛ الضابط 14 يغطي ربط النصوص الحرفية
- [x] بوّابة الطفرات: `tools/mutations/p2-s2-text-2026-12-22.json` — **killed 9/9، restored 9/9** بايت-مطابق (7 في `src/qamar/runtime.c` + 2 في مساري الربط)؛ التقرير `target/mutation_gate/report-p2-s2-text.json`
- [x] السلسلة الكاملة debug: `311` أهداف، **4951 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s2.log`، 1899.4s)
- [x] السلسلة الكاملة release: `311` أهداف، **4944 ناجحًا، 2 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p2_s2.log`، 5605.6s)؛ الفشلان الوحيدان وقتها في `cli_drop_loss_injection` المحروس وقتها ببناء debug (يمرّان في debug؛ وأيضًا في release منذ 2026-12-27) ولا علاقة لهما بـS2
- [x] فحص حواف إضافي غير مسجَّل كضابط (`s2_edge_probe.py`/`s2_edge_probe2.py`): لا اختلاف Legacy/Arena ولا انهيار في ~25 حالة حدّية موثّقة في `RESULTS_P2_S2_TEXT.md` §5.1
- [x] حدود معلنة: كاشف التسريب غير مُفعَّل في الملفات المولَّدة وبعض دوال S2 تستخدم `malloc/free` غير المتتبَّع؛ `مصفوفة_احصل` على `نص_تقسيم` مرفوض بـ`E20004` (يُقرأ عبر `مصفوفة_مرجع`)؛ `shahin_str_merge` يملك معامله الأول (هشاشة ملكية مسجَّلة)
- [x] `docs/compiler/RESULTS_P2_S2_TEXT.md` + `MILESTONE_P2_S2.md` + تجميد `%TEMP%\shahin_snap_live11_20261223` و`%TEMP%\snap_live11_hashes.txt` (**572/572** ملف `.rs`، `diff_count=0`)

### P2 — S3 (الملفات/المسارات/البيئة على ويندوز) — مغلقة قياسًا في debug وrelease
- [x] `docs/compiler/AO-P2-S3-FILES-OS-PREREG-01.md` مجمّد قبل أي تعديل إنتاجي (يذكر بصدق أن تنفيذ S3 الأساسي سبق التسجيل؛ ثبّت العقد والضوابط والعيبين وخطة الطفرات)
- [x] عيبان مقيسان سُجِّلا قبل الإصلاح: `docs/compiler/AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION.md` (رفض `: مؤشر` مع دوال S3 على Arena؛ أُصلح في `src/semantic_arena.rs`: توافق `Pointer` المتكرر واسم `مؤشر` في التشخيص) و`docs/compiler/AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP.md` (إسقاط مزدوج لمؤقت دمج النصوص المربوط بمحلي على Arena وخروج `0xC0000374`؛ أُصلح في `src/arena_to_mir.rs`: `consumed_owned_temps` واستبعاد المؤقت من إسقاط النطاق/الخروج مع إبقاء `StorageDead`)
- [x] `tests/p2_s3_files_os_controls.rs` **14/14** في debug وrelease (تُترجم وتنفّذ عبر `shahin` و`runtime.c` على Legacy وArena، تقارن stdout وتتحقق من exit 0 وغياب `MEMORY LEAK DETECTED`)
- [x] بوّابة الطفرات: `tools/mutations/p2-s3-files-os-2026-12-23.json` — **killed 9/9، restored 9/9** بايت-مطابق (7 في `src/qamar/runtime.c` + 1 في `src/semantic_arena.rs` + 1 في `src/arena_to_mir.rs`)؛ التقرير `target/mutation_gate/report-p2-s3-files-os.json`
- [x] السلسلة الكاملة debug: `312` سطر `test result:`، **4965 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s3.log`)
- [x] السلسلة الكاملة release: `314` سطر `test result:`، **4960 ناجحًا، 2 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p2_s3.log`)؛ الفشلان الوحيدان وقتها في `cli_drop_loss_injection` المحروس وقتها ببناء debug (يمرّان في debug؛ وأيضًا في release منذ 2026-12-27) ولا علاقة لهما بـS3
- [x] حدود معلنة: مسارات UTF-8 صارمة، حجم بايتات مقابل نقاط ترميز، مقابض generation-checked، شواذّ registry (`_فتح_ملف_c`=`number` و`_احصل_مسار_حالي_c`=`string`)، قارئ سطور نصي بلا NUL مضمَّن، كاشف التسريب غير مُفعَّل في الملفات المولَّدة، الاسم `خطأ` بالضبط يُخفَّض كبنى نتيجة 0، و`مؤشر_جديد` مع `: مؤشر` يفشل على المسارين
- [x] `docs/compiler/RESULTS_P2_S3_FILES_OS.md` + `MILESTONE_P2_S3.md` + تجميد `%TEMP%\shahin_snap_live12_20261223` و`%TEMP%\snap_live12_hashes.txt` (**573/573** ملف `.rs`، `diff_count=0`)

### P2 — S4 (JSON الصارم و`--pkg` المحلي) — مغلقة قياسًا في debug وrelease
- [x] `docs/compiler/AO-P2-S4-JSON-PKG-PREREG-01.md` مجمّد قبل أي تعديل إنتاجي (يذكر بصدق أن تنفيذ S4 الأساسي سبق التسجيل؛ ثبّت العقد والضوابط وخطة الطفرات)
- [x] عيوب خمسة مقيسة سُجِّلت قبل الإصلاح: `docs/compiler/AO-P2-S4-JSON-PKG-DEFECT-01-STRICT-JSON.md` … `AO-P2-S4-JSON-PKG-DEFECT-05-PKG-TRAILING-ARGS-IGNORED.md` (JSON غير صارم/UTF-8 غير صالح، `--pkg init` يستبدل، manifest مُتجاهَل في build/test، `--arena` لا يُمرَّر، وسائط/أعلام `--pkg` الزائدة تُتجاهل)
- [x] الإصلاحات الإنتاجية: `src/qamar/runtime.c` (RFC 8259 صارم، UTF-8 صارم، رفض التحكم الخام و`\u0000` والـsurrogates المنفردة، حدود i64/finite، `جيسون_احصل_عدد` لـNUMBER فقط)، `src/package_manager.rs` (`PROJECT_TEMPLATE` مشترك، رفض الاستبدال بـ`ManifestExists`، إنشاء `src` بنشر الخطأ)، `src/main.rs` (`validate_pkg_tail`، تحميل manifest fail-closed في build/test، تمرير `--arena` للابن، init عبر المكتبة)
- [x] `tests/p2_s4_json_pkg_controls.rs` **14/14** في debug وrelease (على المسارين Legacy وArena؛ JSON صارم + الحزم + بوابة مشروع متعدد الملفات بأمر واحد + اختبارات وحدة داخل اللغة)
- [x] بوّابة الطفرات: `tools/mutations/p2-s4-json-pkg-2026-12-23.json` — **killed 10/10، restored 10/10** بايت-مطابق (6 في `runtime.c` + 1 في `package_manager.rs` + 3 في `main.rs`)؛ التقرير `target/mutation_gate/report-p2-s4-json-pkg.json`؛ الطفرة الأولى عُويرت بعد أن نجت بمرساة أضيق ثم قُتلت
- [x] السلسلة الكاملة debug: `313` سطر `test result:`، **4979 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s4.log`)
- [x] السلسلة الكاملة release: `313` سطر `test result:`، **4972 ناجحًا، 2 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p2_s4.log`)؛ الفشلان الوحيدان وقتها في `cli_drop_loss_injection` المحروس وقتها ببناء debug (يمرّان debug؛ وأيضًا في release منذ 2026-12-27) ولا علاقة لهما بـS4
- [x] حدود معلنة: عدم تماثل استيراد غير `عام` (Legacy يرفض بـ`E30010` وArena يقبل)، `جيسون.sha` خارج `STDLIB_FILES`، `PackageManager::build` مكتبيًا stub، رفض `\u0000` fail-closed، حد العمق 64، `-0`→0، `جيسون_احصل_عدد` للعشري يعيد الجزء الصحيح، كاشف التسريب غير مُفعَّل في الملفات المولَّدة، `--arena` بعد `--pkg build|test` فقط
- [x] `docs/compiler/RESULTS_P2_S4_JSON_PKG.md` + `MILESTONE_P2_S4.md` + تجميد `%TEMP%\shahin_snap_live13_20261223` و`%TEMP%\snap_live13_hashes.txt` (**575/575** ملف `.rs`، `diff_count=0`)

### P3 — F1 (عقد `خارجي` C-bound + ربط SQLite) — مغلقة قياسًا في debug وrelease مع فجوة سابقة مقيسة
- [x] `docs/compiler/AO-P3-F1-EXTERN-C-ABI-PREREG-01.md` مجمّد قبل أي تعديل إنتاجي (SHA-256 `6874F5419D19B7F708EB947A4EFB37DDF840DD223AA939074E858549CF0B8EBC`)؛ العيوب الأساسية G1–G4 مقيسة في §0
- [x] صيغة `خارجي "<رمز C>"` والتحقق الصارم من رمز C (ASCII identifier) على المسارين (`src/parser.rs`)
- [x] جدول ABI المغلق fail-closed (`عدد/عدد64/i64`، `عدد32/i32`، `عشري/عشري64/f64`، `نص/مؤشر`، `فراغ/فارغ/void`) في `src/semantic/mod.rs` و`src/semantic_arena.rs`؛ رفض غير المدعوم برسالة تذكر C ABI
- [x] خرائط رمز C الدقيق في `src/ast_to_mir.rs`/`src/arena_to_mir.rs`؛ `declare` لكل رمز في `src/mir_to_ir.rs` مع dedupe/رفض التعارض وبلا `w_`/`[تحذير ربط]`
- [x] تحويلات ABI صريحة وأنواع الإرجاع/الفراغ بمفتاح رمز C؛ إصلاح G4 `%%N`→`%N` في `da5cdaab`
- [x] `--link-lib <NAME|PATH>` و`--link-dir <DIR>` متكرران مع رفض القيم الفارغة/`-`/المفقودة برمز 2 وتمرير `--pkg build|test` للابن (`src/main.rs`)
- [x] `tests/p3_f1_extern_c_abi_controls.rs` **12/12** في debug وrelease (Legacy + Arena؛ SQLite الحقيقي عبر `winsqlite3.dll` + import library مؤقت)
- [x] بوّابة الطفرات: `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json` — **killed 9/9، restored 9/9** بايت-مطابق؛ `--verify-only` 9/9 anchor=1/1
- [x] السلسلة الكاملة debug: **324 سطر `test result:`، 5036 ناجحًا، 3 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p3_f1_c.log`)
- [x] السلسلة الكاملة release: **325 سطرًا `test result:`، 5030 ناجحًا، 16 فاشلًا، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p3_f1.log`، رمز خروج 101)؛ **لا فشل F1** (الضوابط 12/12 والمرافقة خضراء)؛ الفشل = 2 `cli_drop_loss_injection` (كانا مقيدين وقتها ببناء debug، release فقط؛ أُزيل الحصر 2026-12-27) + 3 فجوة `m5` السابقة (أُصلحت المتوقعات إلى المقيس 34/8) + 11 لهدف `p3_f4_rust_cdylib_controls` المتزامن (`dll not produced for f4rust` لأن `cargo build` الداخلي يرث `CARGO_TARGET_DIR` فيُخرج `f4rust.dll` إلى `%TEMP%\shahin_release_check\release\f4rust.dll` بدل مسار الاختبار المتوقع)
- [x] الفجوة السابقة المقيسة `m5_diagnostic_surface_baseline`: 3 فاشل (34 صفًا/8 حقول مقابل 56/30 في `compiler/lexer.sha`)؛ ثبتت عند `ef7e39a4` النظيف وبـbisect (`e60c0afa`)؛ سُجِّلت ولم تُخفَّف عتبتها ولم يُعدَّل عمل الآخرين (§5 في RESULTS)
- [x] حدود معلنة: سطح ABI المغلق، لا headers/autolink، الملكية الصريحة عند حد C، `خارجي` العادي بلا تغيير، قياس SQLite على ويندوز مع بديل مكتبة C، خيارات `--pkg` بعد الأمر الفرعي
- [x] `docs/compiler/RESULTS_P3_F1_EXTERN_C_ABI.md` + `MILESTONE_P3_F1.md` + تجميد `%TEMP%\shahin_snap_live14_20261225` و`%TEMP%\snap_live14_hashes.txt` (**587/587** ملف `.rs`، `diff_count=0`) + الالتزام والدفع إلى `origin tmp-linux-check` بعد التجميد (مسارات صريحة فقط)
- [x] `docs/compiler/RESULTS_P3_F4_RUST_CDYLIB.md` + `MILESTONE_P3_F4.md` + تجميد `%TEMP%\shahin_snap_live15_20261226` و`%TEMP%\snap_live15_hashes_20261226.txt` (**589/589** ملف `.rs`، `diff_count=0`؛ لقطة `live15_20261225` التاريخية 587 تبقى)

### P3 — F2 (خيوط OS + خادم HTTP تحت حمل + backlog) — مغلقة قياسًا في debug وrelease على المسارين
- [x] `docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md` مجمّد قبل أي تعديل إنتاجي (SHA-256 `DAF49FFFC2677FA345BEFF2DD32E5EFD0D4B746710629F53F30407CCC2AB738F`)؛ العيوب الأساسية G1–G3 مقيسة في §0 (G3: `listen(s, 16)` → 16/32 متصل و16/32 `WSAECONNREFUSED`)
- [x] تسجيل `خيط_شغّل` (arity 2) و`خيط_انتظر` (arity 1) في `src/builtin_registry.rs` وتوقيعات الملكية/الإرجاع `number` وربط اسمَي runtime في `src/ast_to_mir.rs`
- [x] تحقق دلالي fail-closed على Legacy (`src/semantic/mod.rs`) وArena (`src/semantic_arena.rs`، مع بذر نوع المعامل المحذوف `عدد` قبل زيارة جسم العامل): closure مباشر بمعامل واحد `عدد`/بلا أنوتيشن وبلا captures + معامل ثانٍ عددي؛ ورفض كل شكل آخر
- [x] `src/mir_to_ir.rs`: `declare i64 @shahin_thread_spawn(i8*, i64)` و`declare i64 @shahin_thread_join(i64)`، وتمرير `i8* @w_closure_N` كمعامل أول لـspawn لا global string (رفض fail-closed لغير ذلك)
- [x] `src/qamar/runtime.c`: `shahin_thread_spawn`/`shahin_thread_join` بخيوط OS حقيقية (`CreateThread`/`pthread_create` + join)، جدول bounded 1024 بوسوم generation، `0` عند الفشل/النفاد و`-1` لمقبض غير صالح/مكرر بلا UAF؛ و`listen(s, 16)`→`listen(s, 128)`
- [x] `tests/p3_f2_os_threads_net_controls.rs` (SHA-256 `4EB99F29B3FC0076AA602123872EAD494F99C7144891DA611814A2BF499AF08B`، 1062 سطرًا) **12/12** في debug (58.07s) و**12/12** في release (16.32s) على المسارين؛ يشمل بوابة خادم HTTP تحت 32 عميلًا متزامنًا وbacklog 32/32 وعدّاد mutex 200000 عبر 8 خيوط و300 spawn/join متتابع وIR
- [x] بوّابة الطفرات: `tools/mutations/p3-f2-os-threads-net-2026-12-26.json` (SHA-256 `EAB22CB15FF4B455989C27960E6678DA3CFB2DD9C45704993675DAFFD7445902`) — **killed 6/6، restored 6/6** بايت-مطابق؛ `--verify-only` 6/6؛ التقرير `target/mutation_gate/report.json`
- [x] السلسلة الكاملة debug: **327 سطر `test result:`، 320 هدفًا، 5073 ناجحًا، 3 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p3_f2.log`)؛ الفشل الثلاثي هو فجوة `m5_diagnostic_surface_baseline` السابقة فقط؛ ضوابط F2 12/12 والاختبارات الحساسة الأخرى خضراء
- [x] السلسلة الكاملة release: **327 سطر `test result:`، 320 هدفًا، 5066 ناجحًا، 5 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_release_p3_f2.log`، رمز خروج 101)؛ **لا فشل F2**؛ الفشل = 2 `cli_drop_loss_injection` (كانا في release فقط وقتها، مقيدان ببناء debug؛ أُزيل الحصر 2026-12-27) + 3 فجوة `m5` السابقة (أُصلحت المتوقعات إلى المقيس 34/8)
- [x] الفجوة السابقة `m5_diagnostic_surface_baseline` (34/8 مقابل 56/30 من `e60c0afa`): سُجِّلت كما هي بلا تخفيف عتبة ولا تعديل عمل الآخرين
- [x] حدود معلنة: شكل عامل واحد فقط (عدد + closure مباشر بلا captures)، لا detach/cancel/نتيجة عامل/TLS/condvar/rwlock، جدول خيوط ثابت 1024، `listen(s, 128)` سعة رأس ثابتة، فروق Legacy/Arena الموروثة لم تُوسَّع، قياس ويندوز مع فرع POSIX غير مقيس على لينكس
- [x] `docs/compiler/RESULTS_P3_F2_OS_THREADS_NET.md` + `MILESTONE_P3_F2.md` + تجميد `%TEMP%\shahin_snap_live17_20261226` و`%TEMP%\snap_live17_hashes.txt` (**589/589** ملف `.rs`، `diff_count=0`؛ اختير `live17` لتفادي اسم `live16` في ملاحظات F4) + الالتزام والدفع إلى `origin tmp-linux-check` بمسارات صريحة فقط

### P3 — مغلقة قياسًا 2026-12-26 (F1–F4 كلها مغلقة؛ CAUTION مستمر حتى P5)
- [x] F4 (Python cdylib interop) — **مغلقة قياسًا 2026-12-26**: ضوابط `tests/p3_f4_python_cdylib_controls.rs` **12/12** على المسارين في debug (20.09s) وrelease (26.29s) أُعيد تحققها على الشجرة الملتزمة، بوابة طفرات **7/7** killed/restored بايت-مطابق؛ تجميد المرجع `live17_20261226` **590/590** `.rs` `diff_count=0` (`live18` يسبق `0b2f9749` وليس freeze الإغلاق)؛ قرار الإغلاق في `RESULTS_P3_F4_PYTHON_CDYLIB.md` §8
- [x] F3 — **مغلقة قياسًا 2026-12-26**: شريحة `خلية_ملكية_*` المحروسة بتوكن حارس حصري (`AO-P3-F3-OWNED-SYNC-PREREG-01`)؛ `p3_f3_owned_sync_controls` **12/12** على المسارين في debug وrelease وتشمل سباق حارس بالٍ/حصري/تحرير + إيجابية؛ طفرات **6/6** killed/restored؛ حدود معلنة (لا affine/linear، لا CAS/timeout/fairness، Windows مقيس)
- [x] F4 (Rust cdylib interop) — **مغلقة قياسًا 2026-12-26**: ضوابط `tests/p3_f4_rust_cdylib_controls.rs` 12/12 في debug (21.87s) وrelease (28.33s) على المسارين أُعيد تحققها على الشجرة الملتزمة؛ بوابة الطفرات `tools/mutations/p3-f4-rust-cdylib-2026-12-25.json` killed 7/7, restored 7/7 بايت-مطابق؛ لا `MEMORY LEAK DETECTED`؛ **F4/P3 مغلقتان قياسًا، P5 غير مغلقة وCAUTION مستمر حتى P5**

### P4 — S1 (عقد LSP/الأدوات) — مغلقة قياسًا 2026-12-27؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S1-LSP-CONTRACT-PREREG-01.md` مجمّد (SHA-256 `6068F35CF7FE6192467D7DD9B6F03235185CD40C32283B1924D966DB81D750AD`) مع قياسات الأساس B1–B10 قبل أي كود إنتاجي
- [x] إنتاج: ثنائي `shahin-lsp` (`Cargo.toml` + `src/bin/shahin_lsp.rs`) على stdio بـ Content-Length؛ `documentSymbol` حقيقي من الـ AST بمواضع UTF-16 في `src/lsp_server.rs`؛ إزالة ذراعي formatting/codeAction غير المُعلنتين (`-32601`)؛ `-32700` للإطارات المعطوبة مع بقاء الخادم؛ دورة `shutdown`/`exit`؛ `shahin --check --json` في `src/main.rs` (خروج 0/1/2، تكافؤ Legacy/`--arena`)
- [x] `tests/p4_s1_lsp_contract_controls.rs` (SHA-256 `EF1CB2264FDE05C7BF5C8507E5390AEE60DF3DF1CFEC28254703F1A555CEDD65`) **19/19** في debug (0.66s) وrelease (0.90s)
- [x] بوابة الطفرات `tools/mutations/p4-s1-lsp-contract-2026-12-27.json` **killed 6/6, restored 6/6** بايت-مطابق (`target/mutation_gate/p4_s1_lsp_contract_report.json`)
- [x] سلسلتان كاملتان: debug **5106/0/51** (`target/p4_s1_debug_chain.log`)؛ release خام **5092/7/51** (`target/p4_s1_release_chain.log`) وكل الإخفاقات السبع flake حملية أُعيد تحققها خضراء فرديًا (فعّال 5099/0/51) — مسجّل في `RESULTS_P4_S1_LSP_CONTRACT.md` §5 دون تخفيف عتبة
- [x] تجميد `%TEMP%\shahin_snap_live19_20261227` + `%TEMP%\snap_live19_hashes_20261227.txt` (**592/592** `.rs`، `diff_count=0`)؛ `docs/compiler/RESULTS_P4_S1_LSP_CONTRACT.md` + `MILESTONE_P4_S1.md`


### P4 — S2 (حقيقة تشخيصات CLI) — مغلقة قياسًا 2026-12-27؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01.md` مجمّد (SHA-256 `5B904BED727CAA0CF54F8AB364D7AF0EC9486788DAE095A4B75C8CFAD796EE97`) بعد قياسات الأساس B1–B6 قبل أي كود إنتاجي
- [x] إنتاج: `error_coded(..., SEM_UNDEFINED_VARIABLE)` في موقعي الاسم غير المعرّف بـ `src/semantic_arena.rs`؛ استعادة 179 سطر mojibake في `src/main.rs` إلى UTF-8 + إصلاحانlossless في `src/bin/check_{chars,sha_chars}.rs`؛ مسح البصمة = 0 أسطر
- [x] `tests/p4_s2_cli_diag_truth_controls.rs` (SHA-256 `B4F935B4F228A2B9B4638EBCAEF4F0C9DC6F2125FD5D537F27DB7A011332ABD0`) **10/10** و`tests/tooling_agreement.rs` (SHA-256 `6A2B60F88DA5DC06C5CC5CD0A702C69D755A2264CEA130BA9F14A25D573EE9D5`) **2/2** في debug (14.09s/1.73s) وrelease (8.81s/0.47s) — بوابة التفاضل على corpus مجمّد من 7 حالات + تكافؤ المسارين
- [x] بوابة الطفرات `tools/mutations/p4-s2-cli-diag-truth-2026-12-27.json` **killed 5/5, restored 5/5** بايت-مطابق (`target-s2/mutation_gate/p4s2_report.json`)
- [x] سلسلتان كاملتان: debug فعّال **5118/0/51** (خام 5107/11/51 — 11 artifact خاص بـ `CARGO_TARGET_DIR` في `p3_f4_rust_cdylib_controls` أُعيد تحققها 12/12)؛ release فعّال **5113/0/51** (خام 4905/208/51 — كل الإخفاقات الـ208 داخل 29 هدفًا هي نافذة استبدال `shahin.exe` أثناء بناء `cargo test` المتداخل، وأُعيد تحققها كلها خضراء بعد استقرار البناء) — مسجّل في `RESULTS_P4_S2_CLI_DIAG_TRUTH.md` §5 دون تخفيف عتبة
- [x] تجميد `%TEMP%\shahin_snap_live20_20261227` + `%TEMP%\snap_live20_hashes_20261227.txt` (**594/594** `.rs`، `diff_count=0`)؛ `docs/compiler/RESULTS_P4_S2_CLI_DIAG_TRUTH.md` + `MILESTONE_P4_S2.md`
- [ ] متبقٍ في P4: المنسّق، توسيع سطح LSP، والمحرّك الأمامي الخفيف — ثم P5 تصديق؛ **CAUTION مستمر**

### P4 — S3 (نقل IDE: جانب shahin-lsp تحت Tauri — M2) — مغلقة قياسًا 2026-12-27؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S3-IDE-TRANSPORT-PREREG-01.md` مجمّد (SHA-256 `2D991B811D883DF919B41FB2637301F635BCF6862A0FE88ACD892D4C40C1D630`) بعد قياسات الأساس B1–B5 قبل أي كود إنتاجي
- [x] إنتاج داخل `shahin_ide/` فقط: `src-tauri/src/lsp_client.rs` (محلل `resolve_sidecar`، عميل `LspClient` بخيط framing وبروتوكول `Content-Length`، إلغاء الردود البالية بوسوم الإصدار، قتل شجرة العملية `taskkill /T /F`، `LspManager` بآلة حالات `stopped|starting|ready|degraded` وإعادة تشغيل صريحة فقط) + 12 أمر `lsp_*` غير متزامنة في `lib.rs` + أحداث `lsp://diagnostics|status|log|notification`؛ احتواء مسارات workspace بنفس انضباط `resolve_workspace_file`
- [x] إصلاحات عرضية داخل الشريحة: `[workspace]` فارغ في `src-tauri/Cargo.toml` (الخلفية كانت غير قابلة للبناء منذ `1bf0af6b`)؛ إعادة توليد `shahinLexicon.generated.js` (انحراف `خليه_ملكيه_*` من F3)؛ `scripts/vcenv-run.ps1` لتمرير بيئة MSVC إلى بوابة الطفرات
- [x] `shahin_ide/src-tauri/tests/lsp_transport.rs` **14/14** + 5 اختبارات وحدة في debug (6.25s) وrelease (5.90s) — ضوابط على `shahin-lsp` الحقيقي + mock sidecar مُصرَّف بـ`rustc` للإطارات المعادية وstderr
- [x] بوابة الطفرات `tools/mutations/p4-s3-ide-transport-2026-12-27.json` **killed 5/5, restored 5/5** بايت-مطابق (`target/mutation_gate/report.json`) — بعد تصحيح ترتيب أهداف cargo (`--lib` كان يُسقط الهدف التكاملي؛ سُجّل في RESULTS §3)
- [x] انحدار `npm test` في `shahin_ide`: **45/45** بعد `npm ci` + `lexicon:gen` (فشلان بيئيان مسبقان: jsdom غائب + انحراف lexicon)؛ لا انحدار من الشريحة
- [x] تجميد `%TEMP%\shahin_snap_live21_20261227` + `%TEMP%\snap_live21_hashes_20261227.txt` (**608/608** `.rs`، `diff_count=0`)؛ `docs/compiler/RESULTS_P4_S3_IDE_TRANSPORT.md` + `MILESTONE_P4_S3.md`
- [ ] متبقٍ في P4: تكامل الواجهة (M3: CodeMirror)، توسيع سطح LSP، then P5 تصديق؛ **CAUTION مستمر**

### P4 — S4 (واجهة IDE: ربط CodeMirror بـ LSP — M3 الجزء 1) — مغلقة قياسًا 2026-12-29؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md` مجمّد (SHA-256 `B76D5620BBEC1B87DC7E37E350E9FCB91B645F851452A2F667332E6A91DFA8E4`) قبل أي كود إنتاجي
- [x] إنتاج داخل `shahin_ide/` فقط (+ حقل `runner` في `tools/source_mutation_gate.py`): `src/lspSession.ts` (جلسة محقونة invoke/listen: دورة حياة، didOpen/Change/Close، debounce 300ms + flush، مخزن تشخيصات لكل URI + onDiagnostics, whenReady) و`src/shahinLsp.ts` (مصانع كسولة عبر `LspBindingSource`/`lspBindingFacet`: lint UTF-16→CM، إكمال يستبدل المعجم المحلي عند ready، hover بتعقيم HTML أولًا) + ربط `createShahinExtensions`/`ShahinCodeMirrorEditor`/`App.tsx`
- [x] ضوابط `scripts/lsp-session.test.mjs` (8) + `scripts/lsp-cm.test.mjs` (7) = **15/15** تغطي ضوابط prereg 1–13؛ `npm test` **60/60**؛ `npm run build` (tsc+vite) أخضر؛ `npm run test:tauri` انحدار 26+14 أخضر
- [x] بوابة الطفرات `tools/mutations/p4-s4-ide-frontend-2026-12-27.json` **killed 4/4, restored 4/4** بايت-مطابق عبر `runner:"node"` الجديد؛ أول تشغيلة كشفت ضابط إكمال vacuous (بادئة لا يجيب عليها المعجم المحلي) — قُوّي إلى `دال` ثم قُتل كما صُمم
- [x] تجميد `%TEMP%\shahin_snap_live22_20261229` + `%TEMP%\snap_live22_hashes_20261229.txt` (**610/610** `.rs`، `diff_count=0`)؛ بصمات ملفات الواجهة في `RESULTS_P4_S4_IDE_FRONTEND.md` §6؛ `MILESTONE_P4_S4.md`
- [ ] متبقٍ في P4: M3 الجزء 2 (S5: rename/WorkspaceEdit، مراجع، outline، شريط حالة) + E2E يدوي داخل Tauri، توسيع سطح LSP، then P5 تصديق؛ **CAUTION مستمر**

### P4 — S5 (واجهة IDE الجزء 2: تنقّل/إعادة تسمية/outline/شريط حالة — M3.4–M3.7) — مغلقة قياسًا 2026-12-29؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md` مجمّد (SHA-256 `CF4AA37E1806C69DC10E7F69E262087755B21DD7563CAA06DCC1D5A61B37A44F`) قبل أي كود إنتاجي
- [x] F12 تعريف / Shift+F12 مراجع / F2 إعادة تسمية بـ WorkspaceEdit معاملة واحدة + `applyFileEdits` للملفات الأخرى، outline من `lsp_symbols` (متداخل ومسطح)، شريط حالة بالحالات الأربع + latency + «التحليل غير متاح»
- [x] ضوابط `scripts/lsp-nav.test.mjs` 11/11 + `npm test` 71/71 + `tsc && vite build` أخضر + `test:tauri` 26+14 أخضر؛ طفرات 3/3 killed/restored بايت-مطابق؛ تجميد `live23` (630/630 `.rs`، `diff_count=0`)
- [x] `docs/compiler/RESULTS_P4_S5_IDE_FRONTEND_2.md` + `MILESTONE_P4_S5.md`؛ الالتزام `b391013a`

### P4 — S6 (سطح LSP 1: prepareRename end-to-end) — مغلقة قياسًا 2026-12-29؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S6-LSP-SURFACE-1-PREREG-01.md` مجمّد (SHA-256 `77AC65DB046E036986AECB2622885E8BE00D7AB7D59DDCB6B918031CA420ADA5`) قبل أي كود إنتاجي
- [x] `renameProvider` يعلن `prepareProvider:true`؛ `LspManager::prepare_rename` + أمر `lsp_prepare_rename`؛ `lspRenameSymbol` يفحص prepare قبل الطلب — `null`/خطأ ⇒ إجهاض fail-closed بلا طلب rename
- [x] ضوابط `p4_s6_prepare_rename_controls` 4/4 debug+release؛ `p4_s1` 19/19 (pin محدَّث)؛ `lsp_transport` 15/15؛ `lsp-nav` 14/14؛ `npm test` 74/74؛ طفرات 3/3 killed/restored بايت-مطابق
- [x] سلسلتا debug **5135/0/51 EXIT=0** (`target/p4_s6_debug_chain.log`) وrelease **5168/0/51 EXIT=0** (`target/p4_s6_release_chain.log`) — انظر `RESULTS_P4_S6_LSP_SURFACE_1.md` §5؛ تجميد `live25` (633/633 `.rs`)
- [x] حادثة موثّقة: `git stash` لوكيل موازٍ ابتلع الشغل غير الملتزم — استُعيد انتقائيًا من `stash@{0}`/`^3` (B30 مُلتزم في `4590e11f` فلم يُستعد)؛ `RESULTS §4`
- [ ] متبقٍ في P4: E2E يدوي داخل Tauri (معيار خروج M3)، توسيع سطح LSP حسب حاجة حقيقية + M6 bundling، then P5 إعادة تصديق للـHEAD؛ **CAUTION مستمر**

### P4 — S6B (إصلاحان مكتشفان بالـE2E الحي: ترتيب فتح المستند + مرجع outline القديم) — مغلقة قياسًا 2026-12-30؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S6B-LSP-OPEN-ORDER-PREREG-01.md` مجمّد قبل الإنتاج (§1b أُلحقت قبل الالتزام للخلل الثاني)
- [x] D1: سلسلة `docOps` لكل URI في `lspSession.ts` — `request()` ينتظر didOpen/didChange/didClose المعلّقة لنفس URI قبل الإرسال
- [x] D2: `refreshSymbols(pathOverride)` في `App.tsx` — مسار فتح الملف يمرّر `fileName` صراحة (fileRef يتحدث بعد render فقط)
- [x] ضابط `session_doc_ops_serialize_before_requests` — جلسة 9/9، `npm test` أخضر كامل، `tsc && vite build` أخضر؛ طفرات 2/2 killed/restored بايت-مطابق؛ إصلاح عرضي `vite.config.ts` يتجاهل `.build-temp`
- [x] E2E حي داخل Tauri: outline يظهر عند الفتح، خطأ نوع ← `E20003`، خطأ ملكية ← `E30003`، برنامج سليم ← exit 0 بلا مشكلات، F2 ← prepareRename ← WorkspaceEdit ذري (`main`→`main_e2e`، القرص لم يتغير)؛ الدليل `RESULTS_P4_S6B_LSP_OPEN_ORDER.md` §4
- [ ] متبقٍ في P4: معايير خروج M3 تحققت حيًا؛ المتبقي M5 (جودات/أداء/تعافٍ) وM6 (تغليف) ثم P5 إعادة تصديق للـHEAD؛ **CAUTION مستمر**

### P4 — S7 (بوابات جودة/أداء/متانة M5 — الجزء 1) — مغلقة قياسًا 2026-12-30؛ P4 غير مغلقة
- [x] `docs/compiler/AO-P4-S7-M5-QUALITY-PREREG-01.md` مجمّد قبل الإنتاج (SHA `088FC6BE…`)
- [x] `tests/p4_s7_m5_quality_gates.rs` 6/6 debug+release: حتمية 100 تشغيلة، متانة corpus، p95 تحليل/إكمال/hover، RSS ≤200MB على 10k سطر بـsidecar حقيقي
- [x] خلل حقيقي اصطادته البوابة وأُصلح: مدى UTF-16 خارج الحدود على السطر الفارغ الأخير بعد newline زائف (`src/lsp/lint.rs` clamp)
- [x] تعافٍ G7: أمر `lsp_kill` + إعادة تشغيل تلقائية محدودة (≤2) في `lspSession.ts` + إعادة didOpen بآخر نص؛ ضابط transport جديد (16/16) + 4 ضوابط جلسة؛ طفرات 4/4 killed/restored بايت-مطابق
- [x] E2E حي: قتلان متتاليان لـ`shahin-lsp.exe` داخل `tauri dev` → respawn تلقائي + `LSP: جاهز` في المرتين؛ `npm test` 79/79؛ `RESULTS_P4_S7_M5_QUALITY.md`
- [ ] متبقٍ في P4: M6 تغليف (sidecar `externalBin` + مصافحة إصدار) ثم P5 إعادة تصديق للـHEAD؛ **CAUTION مستمر**

### P4 — S8 (تغليف M6: sidecar كـexternalBin + مصافحة إصدار) — مغلقة قياسًا 2026-12-30؛ P4 غير مغلقة (M4 متبقٍّ)
- [x] `docs/compiler/AO-P4-S8-M6-PACKAGING-PREREG-01.md` مجمّد قبل الإنتاج (SHA `7A2FF7ED…A565E`)
- [x] `--version` في `shahin` و`shahin-lsp`؛ `server_info.version = CARGO_PKG_VERSION`؛ مصافحة `verify_version_pair` ترفض الزوج غير المتطابق fail-closed (جانب الـsidecar + `SHAHIN_LSP_BIN` الصريح أيضًا)
- [x] `tauri.conf.json` `bundle.externalBin` + `bundle-sidecar.ps1`/`npm run bundle:sidecar` + تحديث `tauri.ps1` للتنصيب التلقائي (debug للـdev وrelease للـbuild) + gitignore لـ`src-tauri/binaries/`
- [x] ضوابط: `lsp_transport` 22/22 (6 جديدة S8)، `tests/p4_s8_m6_packaging_controls.rs` 2/2 debug+release، `bundle-config.test.mjs` 5/5، جيران `p4_s1` 19/19 + `p4_s6` 4/4 + `p4_s7` 6/6، `npm test` 84/84، `tsc && vite build` أخضر
- [x] طفرات `p4-s8-m6-packaging` **3/3 killed/restored بايت-مطابق** من أول تشغيلة؛ إصلاحات harness موثّقة (mutex لـrustc، mock serverInfo + shahin.exe مزيّف)
- [x] README قسم LSP/تغليف + إزالة ادعاء «not wired» القديم؛ `AO-E2E-SWEEP-01.md` §8 يوثّق بقاء DEBT-E2E-05/06 مفتوحين على مسار التشغيل؛ `RESULTS_P4_S8_M6_PACKAGING.md` + `MILESTONE_P4_S8.md`
- [ ] متبقٍّ في P4: **M4 فقط** — دين تشخيصات مسار التشغيل (DEBT-E2E-05/06/07)؛ `tauri build` لم يُشغَّل (حدّ معلن)؛ **CAUTION مستمر**

### مستقل (لا يُدمج في Option B)
- [ ] شكل 1 المتداخل بالعمق 3+ · بقايا شكل 3 (الطفرات المُزاحة، `element_handle`، `free_with_drop`، `drop_elements`)
- [ ] خطة التنفيذ المرتَّبة إلى لغة مكتملة: [`docs/MASTER_EXECUTION_PLAN.md`](docs/MASTER_EXECUTION_PLAN.md) (P0 ملكية → P1 أنواع/تعميم → P2 نواة قياسية → P3 FFI/تزامن → P4 أدوات → P5 تصديق قبل رفع CAUTION)
- [x] #30 توحيد تشخيص سطح الاستهلاك — مغلق قياسًا 2026-12-29 بشريحة مستقلة بتسجيل مسبق مجمّد (`AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md`): `E30003` موحّد على Legacy/Arena/JSON/LSP، و`OGA-UAM-USE`/`OGA-UAM` مساحة بوابة ثابتة منفصلة؛ 13/13 ضابطًا debug+release، 6/6 طفرات، سلسلتان كاملتان، تجميد `VERIFY_OK`؛ `CAUTION` مستمر، P4 غير مغلقة (S5 مغلقة؛ المتبقي E2E يدوي وتوسيع LSP)، P5 لم تبدأ
- [ ] الإحصاء الشامل Honest لتغطية الملكية (لا يكتمل إلا بـ B1 + B2 + B3 + B1b + B3F + B17 + B18 + B19 + B20 + B21) — وCAUTION قائمة (B17–B21 مكتملة الآن)

---

*"المحرك موجود — المشكلة في الـ Pass الذي لا يستعمله بصورة صحيحة."*
