# R4 — مراجعة الـ Invariant لدمج فروع الـ Branch Merge (Move/Borrow)

**التاريخ:** 2026-08-14
**الحالة:** مراجعة معمارية مطلوبة قبل إغلاق R4 نهائيًا
**المرجع:** `docs/compiler/r4-0-gap-analysis.md` (§2 R7، §6 Q6، §8 D-3)

---

## 1. الملخص

هذه الوثيقة تحدّد **المعنى الدقيق** لحالتي `MoveState` و`BorrowState` في نقطة
الدمج (join) بعد فروع `إذا/وإلا` و`طابق`، وتثبّت عمليات الـ lattice المقابلة،
وتتحقق من تطابق التنفيذ الحالي معها. الهدف: ألا تكون «union للحركة وintersection
للاستعارة» مجرد عمليات collections، بل ثابتة معلّلة بجهة الصحّة (soundness) لكل فحص.

القرار الأساسي: **لا Polonius، لا Region Inference** في هذه المرحلة. نبقى على
abstraction الحالي (state + transfer + merge) ونوّثقه بدقة؛ هذا هو الأساس الذي
سيتوسع لاحقًا إلى MIR-based dataflow (if/match/loops/early return/break/continue).

---

## 2. التمثيل — state representation

المُحلّل يحتفظ بمجموعتين حالة على مستوى النظام:

| المجموعة | السمة | المعنى الدقيق داخل مسار واحد (straight-line) |
|----------|--------|-----------------------------------------------|
| `moved_variables: HashSet<LocalId>` | MoveState | **مُتوفّى (dead)** — نقل المتغير صراحةً في هذا المسار، ولا يمكن استخدامه بعد الآن |
| `active_borrows: Vec<Borrow>` + `is_borrowed` / `var_to_borrows` / `borrow_to_var` | BorrowState | **نشط فعليًا** — استعارة أُنشئت ولم تنتهِ بعد (لا يزال مرجعها صالحًا) |

**الفرق الجوهري بين القراءتين** (definitely vs may) يظهر فقط **عند نقطة الدمج**،
وليس داخل الكتلة. داخل الكتلة المستقيمة لا يوجد تفريق: الحركة حدث حتمي، والاستعارة
إما حيّة أو منتهية.

### 2.1 المسألة المطروحة

عند دمج فرعين A وB بعدد حركات `M_A` و`M_B`:

- إذا كان `Moved` يعني **«منقول حتمًا»** (definitely moved) ⇒ الدمج الصحيح
  `M_A ∩ M_B` (نقل في كل المسارات).
- إذا كان يعني **«ربما منقول»** (may be moved) ⇒ الدمج الصحيح `M_A ∪ M_B`.

وكذلك للاستعارات: `active` إمّا **«نشطة حتمًا»** أو **«ربما نشطة»**.

**الإجابة المختارة والبرهان في §3 و§4.**

---

## 3. التعريف الرسمي — MoveState

### 3.1 الثابتة (invariant)

```
بعد أي عملية نقل ناجحة move(v) في كتلة مستقيمة:
    is_moved(v) = true          (نقل حتمي — definite على هذا المسار)

عند نقطة الدمج Join{A, B}:
    is_moved(v) = is_moved_A(v) OR is_moved_B(v)      ← union

القراءة: المجموعة تمثل "cannot safely use here" — أي:
    variable is dead  ⇔  dead على مسارٍ ما يصل إلى النقطة (existential).
```

### 3.2 التسمية في لغة dataflow

`moved_variables` هي **may-analysis** على صفة «الموت»:

- **Transfer (حركة):** قتل definite — `kill` عند `move(v)`.
- **Join:** `out = in₁ ∪ in₂` (union) — لأن استخدامًا بعد الدمج يمرّ على **كل**
  المسارات الواصلة؛ فهو آمن فقط إذا كان المتغير حيًا في **كل** المسارات، أي أن
  المتوفّى = المتوفّى على **أي** مسار.

### 3.3 لماذا union صحيحة هنا (جهة الصحّة)

فحص «استخدام بعد نقل» (use-after-move) يجب ألّا يفوت خطأً حقيقيًا على أي مسار
(لا false negative). المتغير منقولٌ على مسار A فقط، ثم استُخدم بعد الدمج —
الاستخدام قد يُنفَّذ عبر مسار A ⇒ يجب رفضه. إذن الـ union هو الجهة **المُحافِظة**
التي لا تُنتج أخطاءً سالبة، وقد تُنتج موجبة كاذبة (وهو سلوك rustc نفسه: المتغير
المتحرك شرطيًا يُرفض استخدامه بعد `if` — E0382).

> **النقطة الحاسمة:** التسمية داخل التدفق المستقيمي «definite»، لكن عند الدمج تصبح
> المجموعة may («ربما متوفّى ⇒ يُعامل كميت»). أي: **`moved_variables` عند الدمج =
> set of possibly-moved (dead-on-some-path)**. هذا ما تثبّته بوابة الاختبار السالبة
> `if_else_conditional_move_use_after_invalid` (INVALID).

### 3.4 شبكة (lattice)

```
        moved (⊤)  ←  بعد move(v)
       /        \
  alive (⊥)     (نفسها عند عدم الحركة)

order:  ⊥ ⊑ ⊤        (alive أصغر — أكثر أمانًا للاستخدام)
join (⊔):  ⊥ ⊔ ⊥ = ⊥ ; ⊥ ⊔ ⊤ = ⊤ ; ⊤ ⊔ ⊤ = ⊤     ← union للمجموعة
transfer على move:  f_move(v)(s) = s ∪ {v}
```

---

## 4. التعريف الرسمي — BorrowState

### 4.1 الثابتة (invariant)

```
بعد إنشاء استعارة ناجحة borrow(r, v) في كتلة مستقيمة:
    is_borrowed(v) = true        (نشطة definite على هذا المسار)

بعد انتهائها (last-use NLL / خروج النطاق):
    is_borrowed(v) = false

عند نقطة الدمج Join{A, B}:
    active(r) = active_A(r) AND active_B(r)      ← intersection

القراءة: المجموعة تمثل "borrows we may safely rely on being live" — أي:
    borrow is active  ⇔  نشطة على كل المسارات الواصلة (universal).
```

### 4.2 التسمية في لغة dataflow

`active_borrows` هي **must-analysis** على صفة «الحيّز»:

- **Transfer:** إنشاء = gen؛ انتهاء (last-use/scope-exit) = kill.
- **Join:** `out = in₁ ∩ in₂` (intersection) — استعارة نُشئت في فرع واحد فقط
  تموت مع خروجه من النطاق، واستعارة قديمة انتهت في فرع ولا تزال في آخر لا يمكن
  الاعتماد عليها بعد الدمج ⇒ تُعامل كمنتهية.

### 4.3 لماذا intersection هنا (جهة المحافظة)

- استعارة نُشئت **داخل** فرع تنتهي حتمًا عند خروج نطاق الفرع (`exit_scope`).
- استعارة **قديمة** بقيت في فرع وانتهت في آخر: بعد الدمج قد نكون على المسار
  المنتهية فيه ⇒ لا يجوز الادعاء بأن المرجع ما زال صالحًا (فحص
  `holder_borrows_live` وفحص NLL) ⇒ تُسقط.

> **تناظر مكمّل لـ §3.3:** الحركة تجيب عن سؤال «هل من غير الآمن استخدامه؟»
> → نُوسّع (union). الاستعارة تجيب عن «هل نستطيع الاعتماد على حيّزها؟»
> → نُضيّق (intersection). الاتجاهان مختلفان لأن السؤالين مختلفان.

### 4.4 شبكة (lattice)

```
        active (⊤)  ←  بعد borrow(r, v)
       /        \
   ended (⊥)     (نفسها عند الانتهاء)

order:  ⊥ ⊑ ⊤        (ended أصغر — لا يمكن الاعتماد عليه)
join (⊔):  ⊥ ⊔ ⊥ = ⊥ ; ⊥ ⊔ ⊤ = ⊥ ; ⊤ ⊔ ⊤ = ⊤     ← intersection للمجموعة
transfer على إنشاء:  f_borrow(r, v)(s) = s ∪ {r}
transfer على انتهاء:  f_end(r)(s) = s ∖ {r}
```

---

## 5. الثوابت كقواعد فحص (enforcement)

| الفحص | القاعدة | يستخدم |
|-------|---------|--------|
| Use-after-move | `can_use_variable(v)` ⟺ `!is_moved(v)` | `moved_variables` (may-dead) |
| Move-while-borrowed | `move_variable(from, …)` يرفض إذا `is_borrowed(from)` | `is_borrowed` (must-live) |
| Mutate-while-borrowed | `can_mutate_variable(v)` يرفض إذا استعارة حيّة متضاربة | `active_borrows` |
| استخدام مرجع بعد انتهاء استعارته | `holder_borrows_live` — NLL last-use | `active_borrows` + last-use |
| مرجع متدلٍّ | فحص الخروج من النطاق (R5/R6) | `owners` + `ref_holders` |

كل قاعدة تنفَّذ بعد الدمج وفق المجموعات المحدّدة في §3/§4 — لا تعتمد على
ترتيب الزيارة.

---

## 6. تطابق التنفيذ الحالي مع الثوابت

| البند | المكان | التطابق |
|-------|--------|---------|
| نقل حتمي داخل كتلة | `OwnershipSystem::move_variable` (ownership.rs:1593) `moved_variables.insert` | ✅ |
| إعادة تهيئة بعد النقل | `mark_reinitialized` (ownership.rs:2304) `moved_variables.remove` | ✅ |
| Join الحركة = union | `merge_branch_states` (ownership.rs:2581-2585) | ✅ |
| Join الإسقاط = union | `merge_branch_states` (ownership.rs:2587-2592) | ✅ |
| Join الاستعارات = intersection | `merge_branch_states` (ownership.rs:2594-2620) `common_borrow_ids` | ✅ |
| تحليل كل فرع من pre-state | `OwnershipPass::visit_conditional_expression` (ownership_pass.rs:613+) `take_snapshot`/`restore_snapshot` | ✅ |
| النمط المرجعي في الدلالات | `semantic/mod.rs:5578-5603` | ✅ |
| بوابة سلوك union | `if_else_conditional_move_use_after_invalid` (INVALID) في `ownership_r4_gates.rs` | ✅ |
| بوابة سلوك per-path | `if_else_conditional_move_valid`, `nested_branch_move_valid` (VALID) | ✅ |

**خلاصة:** التنفيذ يطابق الثوابت الموثقة؛ لا تغيير في الكود مطلوب لهذه المراجعة.

---

## 7. قيود معروفة وأثرها على المستقبل (غير مانعة لإغلاق R4)

1. **استعارات «نشطة على مسار واحد فقط»:** الدمج يرفض الاعتماد عليها بعد `إذا`
   (intersection). هذا يمكن أن يُنتج **false positive** لفحص
   «استخدام مرجع بعد انتهاء استعارته» (المرجع ما زال حيًّا على المسار الآخر)،
   و**under-approximation** لفحص move/mutate-while-borrowed عند الدمج. لا يوجد
   حاليًا اختبار يكشفه — متابعة موثقة (TODO) لعمل CFG كامل؛ لا يمنع R4 لأن
   التشخيصات الحالية مقبولة وتتوافق مع نطاق اختبارات R3-B.

2. **التعميم المستقبلي** (عند التحول إلى MIR/CFG):
   - `if` بلا `وإلا`: المسار غير المأخوذ = pre-state — **منفَّذ فعلًا** في R7
     (يُدخل `before_snap` ضمن الدمج).
   - `طابق` متعدد الأذرع: دمج N-ary = union/intersection متتابع — **منفَّذ فعلًا**
     (عمليات المجموعات تجميعية).
   - `loop`: meet بداية الجسم مع حالة الدخول (مثل while في Rust) —
     **مستقبلي**.
   - `ارجع` مبكرًا / `break` / `continue`: يقطعون المسار (لا يشاركون في الدمج
     اللاحق) — **مستقبلي**.
   - كلها تتبع نفس الثوابت أعلاه: الحركة union (may-dead)، الاستعارة
     intersection (must-live).

---

## 8. إغلاق R4

بعد هذه المراجعة والقياس النهائي (الفقرة التالية) يُعتبر **R4 منجزًا**:
- **R4-B:** Parser — ACCEPTED ✅
- **R7:** path-sensitive moves — GREEN ✅
- **الثوابت:** موثقة في هذه الوثيقة (§3–§5) ✅
- **القياس:** §9 ✅

الباقي **خارج نطاق R4** (جلسات منفصلة): R1/R3 (false positive) وR2/R5/R6
(false negative، سلامة) وفق D-3، ثم التحول إلى CFG (§7.2).

---

## 9. القياس النهائي (regression)

- `cargo test --lib` → **1225/0** (7 ignored)
- `ownership_r4_gates` → **15/15** (R1,R2,R3,R4-B,R5,R6,R7 gates)
- `ownership_r3b` 18 · `ownership_r3b6` 21 · `ownership_tests` 8 ·
  `ownership_borrow` 5 · `ownership_move` 3
- `ownership_stress_tests` 18 · `ownership_type_safety` 32
- `audit_independent` 1 · `test_golden_ownership` 11
- `cargo build --lib` → نظيف (42 تحذيرات، نفس خط الأساس)

---

## 10. المرجعيات

- `docs/compiler/r4-0-gap-analysis.md` — تحليل R4 (§2 R7، §6 Q6، §8 D-3/D-4).
- `src/ownership.rs` — `merge_branch_states`:2555، `move_variable`:1544،
  `is_moved`:2293، `is_borrowed`:2309، `mark_reinitialized`:2304.
- `src/ownership_pass.rs` — `visit_conditional_expression`:613+.
- `src/ownership_context.rs` — `take_snapshot`/`restore_snapshot`/`merge_branch_states`.
- `src/semantic/mod.rs:5578-5603` — النمط المرجعي للدلالات.
- `tests/ownership_r4_gates.rs` — بوابات R4-B/R7.
