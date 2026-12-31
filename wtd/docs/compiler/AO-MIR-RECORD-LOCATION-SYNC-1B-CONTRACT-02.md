# AO-MIR-RECORD-LOCATION-SYNC-1B — Contract and Evidence Order 02 (Rev 02)

**Status:** `CONTRACT / EVIDENCE` — authorized by the owner ("ابدا … لك التفويض").
**Implementation:** STILL NOT AUTHORIZED — Rev 02 is the *contract revision*; implementation is a separate, subsequent gate.
**Git mutations:** PROHIBITED (no `add` / `commit` / `stash` / `reset` / `clean`).
**Nature:** document only. No source, test, MIR, or gate file was modified by Rev 02.
**Branch / HEAD:** `milestone/i9.3` @ `df1efa21163294ed85ada81906b8ae34d5020691`.
**Supersedes:** `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-01.md` (Rev 01) as the governing contract; Rev 01 is retained as the historical evidence record.
**Governed by / revised in light of:**
`AO-MIR-RECORD-LOCATION-SYNC-1A-CLOSURE-REVIEW-01.md` (C1, C2) ·
`AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-REVIEW-01.md` (N1, N2, N3, `[RISK]` silent edge-drop) ·
`AO-MIR-RECORD-LOCATION-SYNC-1B-CFG-RISK-MEASUREMENT-01.md` ·
`AO-MIR-RECORD-LOCATION-SYNC-1B-CFG-RISK-WITNESS-01.md` ·
`AO-MIR-RECORD-LOCATION-SYNC-1B-C2-E1-ADJUDICATION-01.md` ·
`AO-MIR-RECORD-LOCATION-SYNC-1B-MEASUREMENT-CONSOLIDATION-01.md`.

**Evidence tags:** `[SRC]` source read (file:line) · `[EXE]` measured with the current working-tree binary · `[BASE]` measured with the `df1efa2` baseline binary · `[OPEN]` not settled · `[RISK]` unproven risk · `[CLAIM]` asserted, pending implementation.

---

## ملخّص تنفيذي (Arabic executive summary)

Rev 02 يجمع **أدلة سلوكية جديدة** (لم تكن في Rev 01) ويوسّع نطاق **C1** من ثلاثة بنود
إلى ستة، ويضيف **شرط ازدواج (coupling)** صارمًا. الخلاصة:

1. **نموذج الخلل موحَّد:** المصدر الجذري واحد — **الخلط بين "هوية الكتلة" و"موقعها في
   المتجه"**. الهوية `BlockId = usize` تُشتق من `blocks.len()` عند الإضافة (`mir.rs:862`)،
   فتنفصل عن الموضع بمجرد حذف/إعادة ترتيب كتلة. كل الطبقات (CFG، حلّ السجلات، العدّاد،
   الممرات، كاشف NLL) تفترض ضمنيًّا `id == index`.

2. **الطبقة الأخطر — CFG صامت:** `ControlFlowGraph::add_edge` تُسقط الحافة **بصمت** إذا كان
   الهدف خارج المدى (`mir.rs:1262`)، و`successors`/`predecessors` تُرجع `&[]` بصمت عند
   معرّف خارج المدى (`mir.rs:1270-1279`). هذا **ناقل فشل-مفتوح**: تحليل يفقد حافة ولا يُبلِّغ.

3. **الأثر السلوكي مُثبت [EXE]:** عند تصنيع فجوة معرّفات + سجل نقل، تُصبح إحداثيات السجل
   بائتة/خارجة المدى، فيُتجاوَز فحص UAM صامتًا، وتُصدر تشخيصات `FALSE-MOVE` كاذبة،
   وينشأ انحرافا حكم (C2: `Accept→Reject`، E1: `Unavailable→Reject`).

4. **لكن الاتجاه المرصود فشل-مغلق لا فشل-مفتوح:** تسوية C2/E1 أثبتت أن **كلا الحكمين
   صحيح** (استخدام-بعد-نقل حقيقي؛ `متغير ص = س` نقل لأن النص خطي)، والأساس هو من أخطأ.
   أي: **لا قرار بوابة خاطئ من الشيفرة الحالية** — يتوافق مع تصنيف «كامن».

5. **الخطر القرارى الأهم — إصلاح C1 بمعزل = فشل-مفتوح:** في U2/C2/E1 يكون التزام
   `OGA-UAM` = `Satisfied` مع `uam_checked=0` (الفحص المسؤول لا يجرى)، والالتزام الفاشل
   الوحيد هو `OGA-MOVE` عبر `FALSE-MOVE` البائت. فإزالة إشارة السجل البائت (جوهر الإصلاح)
   تُحوِّل هذه الحالات إلى `Accept` ⇒ **قبول كاذب**، ما لم يُصلَح فحص UAM وحفظ النقل معها.

6. **القرار:** يجب أن **يُشحَن C1 مزدوجًا** مع (i) تقييم UAM على إحداثيات الهوية،
   و(ii) حفظ النقل عبر الطي الثابت. **لا تنفيذ** قبل اعتماد Rev 02.

---

## 0. ما تغيّر في Rev 02 (Delta عن Rev 01)

| المحور | Rev 01 | Rev 02 |
|---|---|---|
| نطاق C1 | 3 بنود (CFG، حذف بلا إعادة ترقيم، إشارة) | **6 بنود** (§6) |
| دليل سلوكي | بنيوي فقط | **مُثبت [EXE]** عبر شاهد موجَّه (§2.2) |
| اتجاه الخطر | «كامن، قد يتحول لفشل-مفتوح» | **فشل-مغلق حاليًّا**؛ والخطر المفتوح في **الإصلاح** نفسه (§3) |
| الاقتران | غير مذكور | **شرط ازدواج إلزامي** (§3) |
| حلّ النزاعات N1/N2/N3 | — | مُعالَجة صراحةً (§5) |
| التصميم | Design B موصى به | Design B محدَّد + بديل Design C (`[OPEN]`) (§4) |
| شواهد الانحدار | عامة | **مسمّاة: U2, C2, E1** (§7) |

---

## 1. نموذج الخلل المؤكَّد (Confirmed Defect Model)

المصدر الجذري الواحد: **`BlockId` (هوية) و index (موضع) غير مفصولين**، والشفرة تفترض
`id == index`. الهوية تُمنح في `add_block` بـ `id = self.blocks.len()` `[SRC mir.rs:861-862]`،
فيتساوى الاثنان لحظة الإضافة فقط، وينفصلان بعد أي حذف/إعادة ترتيب.

### 1.1 الطبقة A — بناء CFG وتمثيله
`[SRC mir.rs:1026-1046]` `build_cfg` يجمع خلفاء كل كتلة من `Goto(target)`،
`SwitchInt{targets, otherwise}`، `Call{target, ..}` ثم `cfg.add_edge(bb.id, s)`.
`[SRC mir.rs:1261-1266]` `add_edge`:
```rust
if from < self.successors.len() && to < self.predecessors.len() {
    self.successors[from].push(to);
    self.predecessors[to].push(from);
}
```
⇒ **إسقاط صامت** للحافة عندما `to >= num_blocks` (هدف خارج المدى) أو `from >= num_blocks`.
`[SRC mir.rs:1268-1279]` `successors`/`predecessors` تُرجع `&[]` بصمت عند معرّف خارج المدى
(`.get(block).map(as_slice).unwrap_or(&[])`).
`ControlFlowGraph::new(num_blocks)` (`[SRC mir.rs:1254-1257]`) يحجز `num_blocks` خانة فقط.
**الأثر:** تحليل يقرأ `successors` لكتلة بهوية خارج المدى يرى **صفر خلفاء** ⇒ «نهاية مسار»
كاذبة ⇒ إمكان فشل-مفتوح (تحليل ملكية/NLL لا يرى مسارًا فعليًّا).

### 1.2 الطبقة B — حلّ السجل إلى موقعه
`[SRC ownership_gate.rs:769-778]` `effective_record_location`:
```rust
block: rec.location.block,
statement: func.blocks.get(rec.location.block)   // ← الموضع يُفهرس بالهوية
              .map(|b| b.instructions.len()).unwrap_or(0),   // terminal case
// else: rec.location
```
⇒ **الهوية تُستخدم كموضع**. إذا فُقدت كتلة أو أُعيد ترقيمها بلا ترحيل السجل، يُحلّ السجل إلى
**الكتلة الخطأ** أو إلى `unwrap_or(0)`. (و`effective_drop_location` بالمثل `[SRC :785-792]`.)

### 1.3 الطبقة C — جرد المُصدِّر
`[SRC ownership_gate.rs:797-820]` `collect_emitted_moves` يعمل بفهرس المتجه
`for (bidx, block) in func.blocks.iter().enumerate()` ويسجّل `Location { block: bidx, .. }`.
⇒ **مصدر مفاتيح بالفهرس**، بينما السجل يحمل هوية (§1.2). **الانضمام** بينهما (§1.6) يفشل.

### 1.4 الطبقة D — الممرات المُعدِّلة للكتل
- `[SRC mir_optimize.rs:87]` طور DCE الأول: `retain(...)` يحذف الكتل غير القابلة للوصول
  **بلا إعادة ترقيم** ⇒ فجوات معرّفات دائمة.
- `[SRC mir_optimize.rs:41-172]` `dead_code_elimination_reporting_indexed` يُنتج خرائط
  إزاحة **مفتاحها `block.id`** (`:167`) — تظهر في 1A.
- `[SRC mir_optimize.rs:20-32]` `dead_code_elimination` (المسار المستخدَم في التخفيض)
  **يُهمل** خرائط الإزاحة (`_index_shifts`).
- `[SRC mir_canonicalize.rs:439]` `renumber_blocks` يُحدِّث `id`/المُنهِي/`entry`/`return`
  **فقط** — لا السجلات ولا `borrows`/`drops`.
- `[SRC ast_to_mir.rs:6848]` التخفيض يستدعي `mir_optimize::optimize_mir(&mut func.blocks)`
  (‏**قبل** `canonicalize`، افتراضيًّا؛ إلغاء عبر `SHAHIN_NO_MIR_OPT` `[SRC :6844]`) — بلا
  أي ترحيل سجلات.
- `[SRC mir_canonicalize.rs:29-99]` `remove_empty_blocks`/`merge_linear_blocks` تعيدان
  ترتيب/حذف الكتل قبل الترقيم.

### 1.5 الطبقة E — كاشف NLL
`[SRC detector_nll.rs:345-362]` `reachable_blocks` بحجم `func.blocks.len()`، تُعلَّم
`reachable[b]` بالهوية `b` (مع حراسة `b >= reachable.len()` `:352`).
`[SRC detector_nll.rs:400-430]` طور الأدلة يمرّ على **المواضع** `0..in_states.len()` ثم
يُفهرس `func.blocks[block_id]` و`reachable[block_id]` — **خلط هوية/موضع** صريح.

### 1.6 الثابت المنتهَك (single invariant)
> **I1:** عند زمن البوابة، لكل سجل حيّ `r` قيمته `r.location.block` **هوية**؛ ولكل تحليل
> يقرأ/يكتب الكتل، فإن كل فهرسة للمتجه (`blocks[i]`، `successors[i]`) تستخدم **الموضع**؛
> ويجب أن يُطبَّق تحويل صريح بين النظامين.
> الشيفرة الحالية **تنتهك I1** في كل الطبقات A–E، وتفترض `id == index` ضمنًا.

---

## 2. الأدلة السلوكية

### 2.1 قياس corpus (read-only) `[EXE]`
- 472 ملفًا شُغِّل، 240 أنتجت كتل MIR. `[EXE]`
- **5/240** ملفًا بمعرّفات ≠ مواقع (40 كتلة). `[EXE]`
- **12** كتلة بمعرّفات خارج المدى (حالة بلغت 32 معرّفًا مقابل 23 كتلة). `[EXE]`
- **صفر** تقاطع بين فجوات المعرّفات وسجلات النقل ⇒ لم يُثبت قرار خاطئ على corpus. `[EXE]`
- الجذر تاريخي: سابق للتغييرات غير المودَعة. `[BASE]`

### 2.2 الشاهد الموجَّه `[EXE]`
بُنيت ملفات مُصنَّعة تجمع فجوة معرّفات + سجل نقل:
- **A1** (ضابط موجب، كثيف): `Reject` (الاثنان)، `moves_classified=1`, `false_move=0` — ضبط سليم.
- سجلات بإحداثيات بائتة/خارجة المدى: `C1 5/0 (n=4)`، `C2 4/0 (n=3)`، `C3 10/0 (n=7)`،
  `D1 6/0 (n=5)`، `D2 10/0 (n=7)`، `D3 5/0 (n=4)`، `D4 8/3 & 11/0 (n=8)`؛
  `ORPHAN_SENTINEL = 18446744073709551615`.
- `scan_use_after_move_p` **يُتجاوَز صامتًا** لسجلات خارج المدى (`blocks.get(id)` → `None`،
  `continue` `[SRC ownership_gate.rs:950]`).
- `collect_emitted_moves` (فهرس) مقابل `effective_record_location` (هوية) ⇒ `FALSE-MOVE`
  كاذب ⇒ `OGA-MOVE` يفشل ⇒ `Reject`.
- **لا حالة `Accept` لمخالفة** ⇒ الفشل المفتوح **غير مرصود** في العينة؛ الاتجاه **فشل-مغلق**.

### 2.3 تسوية C2/E1 `[EXE]`
- دلالة مرجعية: `متغير ص = س` (نص) **نقل** — الدليل `U3` (مصدر وسيط) تُطلِق تحذير المترجم
  `⚠ Local N used after move`؛ `uam_checked=1`. ⇒ قراءة `س` بعده = **استخدام-بعد-نقل حقيقي**.
- **C2** (`Accept [BASE] → Reject [EXE]`): رفض **صحيح**؛ الأساس كان **قبولًا كاذبًا**. لكن
  الوصول إليه عبر `FALSE-MOVE` على `SENTINEL` و`block 4` (‏`n=3`)، لا عبر `OGA-UAM`.
- **E1** (`Unavailable [BASE] → Reject [EXE]`): رفض **صحيح**؛ الأساس كان **تحققًا ناقصًا**.
  الوصول إليه عبر سجل بائت `block 0 stmt 3` (النقل طُوي ثابتًا)، و`OGA-UAM` = `Satisfied`.

### 2.4 مصفوفة الأدلة
| الحالة | الحالي | الأساس | UAM حقيقي؟ | الالتزام الفاشل الوحيد | لو أُزيل السجل البائت |
|---|---|---|---|---|---|
| A1 | Reject | Reject | نعم | — | — |
| U2 (ثابت + قراءة، بلا فجوة) | Reject | Reject | نعم | `OGA-MOVE` | **Accept (كاذب)** |
| C2 | Reject | **Accept** | نعم | `OGA-MOVE` | **Accept (كاذب)** |
| E1 | Reject | Unavailable | نعم | `OGA-MOVE` | **Accept (كاذب)** |
| V5 (نقل وسيط ثم تجاهل) | Accept | Unavailable | لا | — | — |
| D5/D7 (صحيحة) | Accept | Accept | لا | — | — |
| T2 / V3 / V4 (ثابت/إسقاط) | Reject | Reject | تباين | `DBLFREE` | تفاعل قائم مستقل |

---

## 3. ثابت الاقتران (The Coupling Invariant) — بوابة الفشل-المفتوح

> **I2 (إلزامي):** أي تغيير يُزيل/يرحّل سجل نقل بائت (جوهر C1/C2) **يجب** أن يُشحَن معه:
> (a) تقييم `OGA-UAM` على **إحداثيات الهوية**، بحيث يُكتشف الاستخدام-بعد-النقل الحقيقي
> بلا الاعتماد على السجل البائت؛ و
> (b) **حفظ النقل** عبر مسار الطي الثابت، بحيث لا يُخفى نقل حقيقي من MIR.

**التبرير [EXE]:** في U2/C2/E1 الالتزام الفاشل الوحيد هو `OGA-MOVE` عبر `FALSE-MOVE` البائت،
و`OGA-UAM` = `Satisfied` مع `uam_checked=0`. ⇒ إزالة الإشارة البائتة **دون** (a)+(b) تحوّل
هذه الحالات إلى `Accept` = **قبول كاذب**. لذلك: **لا يجوز تنفيذ بند الترحيل منفردًا.**

---

## 4. التصميم الهدف (Design)

### 4.1 Design B — فصل الهوية عن الموضع
**مبدأ:** `BlockId` **هوية ثابتة غير قابلة لإعادة الاستخدام**؛ الموضع في `blocks` يُشتقّ
عبر خريطة `id → index` (أو `HashMap<BlockId, usize>` تُبنى عند الحاجة).
- `add_block` تُمنح هوية **متزايدة أحادية الاتجاه** (`next_block_id`) لا تُعاد أبدًا
  (مخالفةً لسلوك `len()` الحالي `[SRC mir.rs:862]`).
- `blocks` تبقى `Vec<BasicBlock>`، لكن **لا يُفترض `blocks[i].id == i`**.
- تُضاف واجهة قراءة صريحة: `block_index(id) -> Option<usize>` و`block_by_id(id) -> Option<&BasicBlock>`.
- `retire_whole_block_removals`/`renumber` **لا تُشغَّل في مسار السجلات**، أو تُرحّل السجلات معها.

### 4.2 `BlockRewrite` / `apply_block_rewrite` (انتقالي)
كائن يصف إعادة الكتابة: `removed_ids`, `id_remap: old→new?`, `order: Vec<BlockId>`،
ويُطبَّق **ذرّيًّا** على: الكتل، المُنهيات، `entry`، `return`, `borrows`, `move_records`,
`drop_records`, وكل مرجع يحمل `BlockId`. بدونه لا تُبنى أي إعادة كتابة يدوية.
**الشرط:** كل مرجع في §8 يجب أن يمرّ عبر `apply_block_rewrite` — وإلا فجوة.

### 4.3 تقوية CFG (بند C1-1)
- `add_edge`: عند هدف خارج المدى ⇒ **لا صمت**: إمّا استحالة بنيوية (invariant + `debug_assert`)
  وإمّا تسجيل `OGA`/تشخيص صريح (fail-closed). يُمنع الإسقاط الصامت.
- `successors`/`predecessors`: OOR ⇒ خطأ صريح أو `debug_assert`، لا `&[]` صامت.
- `build_cfg`: التحقق من صحة كل هدف قبل الإضافة؛ أي هدف غير صالح = مخالفة I1.

### 4.4 `detector_nll` (بند C1-2)
توحيد المرور على **الهوية**: `in_states`/`reachable` بمفاتيح `BlockId`، والفهرسة عبر
`block_index(id)`. إزالة `func.blocks[block_id]`/`reachable[block_id]` حيث `block_id` موضع.

### 4.5 UAM على إحداثيات الهوية (بند C1-5 / ثابت I2a)
`scan_use_after_move_p` و`effective_record_location` و`collect_emitted_moves` تستخدم **نظام
إحداثيات واحد** = الهوية + فهرس التعليمات داخل الكتلة المرجعية بها. يُمنع `blocks.get(block)`
بافتراض id==index؛ يُستبدل بـ `block_by_id(block)`.

### 4.6 حفظ النقل عبر الطي الثابت (بند C1-6 / ثابت I2b)
عند طي `Assign` ناتج عن نقل (`Move`) إلى نسخ/ثابت، إمّا (i) يُمنع الطي لنقل الأنواع الخطية،
وإمّا (ii) يُنشَأ بديل صريح (`Assign` مع وسم provenance) فلا يضيع النقل. يجب أن يُبقي
`OGA-UAM` قادرًا على رؤية الاستخدام-بعد-النقل.

### 4.7 تقاعد سجل النقل (C2)
- يُضاف `MirMoveRecord.id: MoveId` و`retired: bool` (محاكاة `MirDropRecord`).
- عند إزالة تعليمة `Move` بعينها (DCE/طي)، يُتقاعَد **سجلها** بالمعرّف — **ليس كل سجل في
  الكتلة** (معالجة N3). التقاعد **إحداثيات-دقيق** لا كتلة-كامل.
- `OGA-MOVE` لا يفشل بسبب سجل متقاعد.

### 4.8 بديل Design C — ثابت المعرّفات الكثيفة `[OPEN]`
بديل أقل تدخّلًا: الإبقاء على `BlockId = usize` مع **ضمان كثافة المعرّفات دائمًا**
(`id == index` invariant): إعادة ترقيم إلزامية **مع ترحيل السجلات** بعد كل ممر حاذف/معيد
للترتيب (DCE، remove_empty، merge، canonicalize، التخفيض).
- **مزايا:** سطح تغيير أصغر؛ لا تغيير تواقيع عامة (يعالج N2).
- **مساوئ:** يكسر أي التزام بتثبيت الهوية عبر الزمن؛ يتطلب ترحيلًا في **كل** ممر (خطر نسيان ممر).
- **القرار:** مطروح لاعتماد المالك — كان قراره O4 فصل الهوية/الموضع (Design B). أُثبِت
  `[OPEN]` لأنه يغيّر حجم العمل جوهريًّا.

---

## 5. الاستجابة لملاحظات المراجعة N1/N2/N3

### N1 — جرد المراجع الناقص (CFG/التحليلات/البوابة/`promoted`)
**مُعالَج** بجدول §8 (الجرد الكامل). أُضيفت الطبقات التي غابت في Rev 01:
`build_cfg`, `ControlFlowGraph` (بناء/حواف/خلفاء)، `DataflowAnalysis::analyze`
(`[SRC mir.rs:1318-1325]`)، `detector_nll`, البوابة (`effective_*_location`, `collect_emitted_moves`,
`scan_use_after_move_p`, `evaluate_uam`, `evaluate_move`, `(1c) false_move`)، `promoted`
(`[SRC mir.rs:730]`), `mir_validator`, `ssa`, `liveness_advanced`, `mir_canonicalize`.

### N2 — Design B ليس drop-in (تواقيع `optimize_mir`/`merge`/`remove_empty`/`canonicalize` + `build_cfg`/`add_block`)
**مُعالَج** بمسارين:
- Design B (§4.1): الإبقاء على التواقيع العامة الثابتة حيث أمكن عبر واجهة قراءة
  (`block_index`/`block_by_id`) وإعادة كتابة داخلية؛ وما يلزم تغييره يُوثَّق في جدول الهجرة.
- Design C (§4.8): يحفظ التواقيع العامة (لا يغيّر `optimize_mir(blocks)` الشكلية). مُثبَت
  `[OPEN]` لاعتماد المالك.

### N3 — تقاعد كتلة-كامل يُخطئ سجلات مُرحَّلة
**مُعالَج** بـ §4.7: التقاعد **بمعرّف التعليمة** (`MoveId`) لا بالكتلة؛ ولا يُتقاعَد سجل إلا
إذا زالت **تعليمة النقل الخاصة به** فعلًا، وليس أي سجل نُقل إلى كتلة أخرى سليمة.

---

## 6. شروط الإغلاق (Closure Conditions)

### C1 — فصل الهوية/الموضع (ستة بنود)
- **C1-1 (CFG):** `build_cfg`/`ControlFlowGraph`: لا إسقاط حافّة صامت، ولا `&[]` صامت
  لمعرّف صالح؛ أهداف خارج المدى مستحيلة بنيويًّا أو مُبلَّغة (fail-closed).
- **C1-2 (detector_nll):** إزالة خلط الهوية/الموضع؛ كل فهرسة عبر الهوية.
- **C1-3 (re/renumber + deletion):** أي حذف/إعادة ترقيم للكتل يُحدِّث **كل** المراجع (§8).
- **C1-4 (record migration):** ترحيل `move_records`/`drop_records`/`borrows` عند تغيّر
  الهويات — مُثبت الحاجة (`block >= n`، `ORPHAN_SENTINEL`).
- **C1-5 (UAM on identity):** `OGA-UAM` يجرى على إحداثيات الهوية (يفحص فعليًّا: `uam_checked>0`).
- **C1-6 (move preservation):** النقل يبقى مرئيًّا بعد الطي الثابت.
- **التعريف الشكلي:** لا يوجد `MirFunction` عند زمن البوابة فيه سجل حيّ يشير إلى هوية كتلة
  غير موجودة؛ ولا تحليل يقرأ كتلة بهوية خارج المدى فيرى «صفر خلفاء» كاذبًا (انتهاك I1 = 0).

### C2 — تقاعد/اتساق سجلات النقل
- **C2-1:** كل سجل نقل زالت تعليمته يُتقاعَد بمعرّفه (لا يبقى معلّقًا).
- **C2-2:** التقاعد لا يُخفي مخالفة حقيقية (الاقتران I2) ولا يُنتج رفضًا كاذبًا منفردًا.
- **C2-3:** `OGA-MOVE` لا يعتمد على `FALSE-MOVE` البائت كمصدر وحيد للرفض.

---

## 7. شواهد الانحدار ومعيار القبول

| شاهد | المتوقع بعد الإصلاح | الغرض |
|---|---|---|
| `U2` | `Reject` (بقاء) | يمنع الفشل-المفتوح: UAM حقيقي عبر UAM-الهوية لا عبر السجل البائت |
| `C2` | `Reject` (بقاء) | يضمن بقاء الصحة بعد إزالة `FALSE-MOVE` |
| `E1` | `Reject` (بقاء) | يضمن حفظ النقل (I2b) بعد الطي |
| `A1` | `Reject` | ضابط موجب |
| `D5`/`D7` | `Accept` (بقاء) | لا رفض كاذب لبرامج صحيحة |
| `V5` | `Accept` (بقاء) | تحسّن محفوظ |
| corpus | مصفوفة الحكم **دون تراجع** | لا `Accept→Reject` جديد لصالح برامج صحيحة |

**معيار:** لا يُغلق C1/C2 إلا بمرور الشواهد أعلاه + عدم ظهور `FALSE-MOVE` كسبب وحيد لرفض
+ `cargo test --lib` بدون انحدارات جديدة عن الأساس (1702/29/7).

---

## 8. جرد المراجع (Coverage / Inventory) — استجابةً لـ N1

| # | الموضع | نوع المرجع | هوية/موضع | ملاحظة |
|---|---|---|---|---|
| 1 | `mir.rs:1026` `build_cfg` | كاتب حافة | هوية (`bb.id`) | هدف قد يكون OOR |
| 2 | `mir.rs:1262` `add_edge` | كاتب | كلاهما | إسقاط صامت |
| 3 | `mir.rs:1268/1275` `successors/predecessors` | قارئ | هوية | `&[]` OOR |
| 4 | `mir.rs:861` `add_block` | مانح هوية | `len()` | يعيد الاستخدام |
| 5 | `mir.rs:1318-1325` `DataflowAnalysis::analyze` | قارئ | موضع | `0..num_blocks` |
| 6 | `mir.rs:730` `promoted` | متجه دوال | — | لم يكن في Rev 01 |
| 7 | `detector_nll.rs:345-362` `reachable_blocks` | قارئ | هوية | حراسة OOR |
| 8 | `detector_nll.rs:400-430` evidence pass | قارئ | **موضع** | `blocks[block_id]` |
| 9 | `ownership_gate.rs:769` `effective_record_location` | قارئ سجل | **هوية كموضع** | جوهر الخلل |
| 10 | `ownership_gate.rs:785` `effective_drop_location` | قارئ سجل | هوية كموضع | — |
| 11 | `ownership_gate.rs:797` `collect_emitted_moves` | مُصدِّر | **موضع** | `bidx` |
| 12 | `ownership_gate.rs:925/950/987` `scan_use_after_move_p` | قارئ | هوية | يتجاوز OOR |
| 13 | `ownership_gate.rs:1665` `evaluate_uam` | مستهلك | هوية | `uam_checked` |
| 14 | `ownership_gate.rs:2174-2175` (1c) `false_move` | قارئ | هوية/سنتينل | مصدر `FALSE-MOVE` |
| 15 | `mir_canonicalize.rs:29/99/439` | كاتب | موضع/هوية | لا ترحيل |
| 16 | `mir_optimize.rs:20/41/87/1383` | كاتب | موضع | DCE بلا ترحيل |
| 17 | `ast_to_mir.rs:6848` | كاتب (تخفيض) | موضع | `optimize_mir` |
| 18 | `main.rs:2434-2472` ربط البوابة | مستهلك | — | ترتيب الممرات |

*(القائمة قابلة للتوسعة عند التنفيذ بمطابقة `grep`؛ أي مرجع جديد يُضاف قبل الإغلاق.)*

---

## 9. أسئلة مفتوحة
- **`[OPEN]` تصميم B أم C؟** قرار O4 يرجّح B؛ C أقلّ تدخّلًا ويحفظ التواقيع (N2). يلزم تثبيت.
- **`[OPEN]` موضع إصلاح الطي الثابت:** منع الطي للنقل مقابل وسم provenance.
- **`[OPEN]` سلوك OOR كخطأ صلب** مقابل تشخيص قابل للتعطيل (يجب ألّا يقبل الفشل-المفتوح).
- **`[OPEN]` نطاق `--arena`** مقابل المسار الافتراضي (التخفيض يستدعي `optimize_mir` افتراضيًّا).

---

## 10. الحالة وSTOP
- `HEAD` = `df1efa21163294ed85ada81906b8ae34d5020691` (دون تغيير)؛ 29 ملف `src` كما هي؛
  Rev 02 لم يعدّل أي شيفرة/اختبار/MIR/بوابة.
- **STOP:** Rev 02 مكتمل للمراجعة. **لا تنفيذ** (لا شيفرة/اختبارات) قبل اعتماد المستخدم لهذا
  العقد واختيار Design B/C؛ **ولا عمليات Git** في أي حال.

*هذه الوثيقة عقد للمراجعة فقط، ولا تُفوِّض التنفيذ ولا تُغيّر الشيفرة أو الاختبارات أو MIR أو
سياسة البوابة أو Git.*
