# AO-RENUMBER-ELEMENT-STORE-FACT-ORPHAN-01

**الحالة:** مُصلَح ومُتحقَّق ضمن الشريحة B4 (Option B / #21) — السلسلة الكاملة خضراء (CHAIN_OK)، مجمّد 2026-11-17.
**التاريخ:** 2026-11-17. **المكتشِف:** قياس B4 (خرق HB4-2 ⇒ STOP ⇒ تحقيق).
**الخطورة قبل الإصلاح:** فجوة دليل كاذبة ⇒ `Unavailable` (Halt، بلا artifact) على برنامج قانوني — **ليس** قبولًا غير صوتي؛ الاتجاه fail-closed لكنّه يعطّل برامج صحيحة.

## 1. العيب

`renumber_blocks` (`src/mir_canonicalize.rs`) يبني خريطة old→new بعد دمج/إزالة blocks ويُرحّل:
- معرّفات blocks والـterminators والentry/return،
- مراجع block-id داخل السجلات المفتاحية-الموقع: `borrows.location`، `move_records.location`، `drop_records.location` (عبر `migrate`).

لكنه **أغفل `element_store_facts.block`** — وهو `BlockId` مجرد (ليس `Location`)، فتُرك على معرّف زمن lowering. أي واقعة `Set` سُجّلت في block أُزيل/دُمج لاحقًا تحمل معرّفًا قديمًا لا يطابق أي block في MIR الشحن ⇒ لا تُطابق استدعاء `shahin_array_set` الحقيقي ⇒ `evidence gap` كاذبة ⇒ `OGA-ELEMENT-BORROW-CONFLICT status=Unavailable`.

عيب **موجود مسبقًا** (كان كامنًا لأن وقائع `Set` الوحيدة سابقًا — فرع `array[i]=value` — تُسجَّل غالبًا في blocks مبكرة لا يطالها الدمج، ولأن التخطي الأجوف كان يخفي الدوال بلا وقائع). كشفه B4 when أضاف وقائع الحرفية لمصفوفة ثانية في أواخر الدالة.

## 2. الشاهد المقيس (قبل/بعد)

`tests/srp01/banking_core.sha` (وكذلك `banking_v2.sha`)، المساران، بعد إضافة وقائع B4 وقبل إصلاح الترحيل:

- وقائع المصفوفة الثانية: `array_place: local 64, Set(Int 0/1), block: 42/43` (زمن lowering).
- استدعاءات `shahin_array_set` في MIR الشحن: blocks **39/40** (3 blocks دُمجت قبلها).
- الإحصاء: blocks 1,2 `matched`؛ blocks 39,40 `unmatched` ⇒ `form13_no_evidence=2`.
- البوابة: `checked=4 gaps=2` ⇒ `Unavailable` ⇒ rc=2 (HB4-2 خرق ⇒ STOP).

بعد الإصلاح (debug `ba9ae886` / release `b6a9ec5a`):
- الإحصاء: blocks 1,2,39,40 كلها `matched` ⇒ `form13_no_evidence=0`، `orphan_facts=0`.
- البوابة: `checked=4 gaps=0` ⇒ `Satisfied` ⇒ **Accept** مسارين؛ الخرج 70/80/150/30/30/1/2 صحيح؛ `dblfree_violation=0`؛ `dblfree_unanchored` مطابق لما قبل B4 (legacy 0 / arena 6).

## 3. الإصلاح (ناقل فقط — لا قاعدة بوابة)

في `renumber_blocks` بعد ترحيل `drop_records`، ترحيل مطابق للسجلات الأخرى:

```rust
for fact in mir.element_store_facts.iter_mut() {
    match old_to_new.get(&fact.block) {
        Some(&new) => fact.block = new,
        None => fact.block = crate::mir::ORPHAN_BLOCK_SENTINEL,
    }
}
```

- block ناجٍ ⇒ معرّفه الجديد (نفس دلالة `migrate`).
- block مُزال ⇒ `ORPHAN_BLOCK_SENTINEL`: البوابة تتخطّى الواقعة كغير قابلة للوصول (`reachable.contains`)، **ولا تُعاد توجيهها إلى block مجاور** (نفس سياسة السجلات المفتاحية-الموقع؛ لا اختلاق دليل).
- `merge_blocks` كان يُعيد إرساء الوقائع من block→إلى block قبل الترقيم (`fact.block == from ⇒ to`)؛ الإصلاح يكمل السلسلة عند الترقيم نفسه.

**لا مساس** بـ`evaluate_element_store` ولا `overall_verdict` ولا `pipeline_decision` ولا أي قاعدة ملكية. الإصلاح إضافي-ناقل: يجعل الدليل القائم يصل إلى المستهلك الصحيح.

## 4. كشف النطاق

التسجيل المسبق `PREREGISTRATION_B4.md` جمّد النطاق على «تسجيل واقعة Set في المُخفِضين، إضافي، لا تغيير بوابة». **هذا الإصلاح إضافة نطاق مكتشفة أثناء القياس** (STOP ⇒ تحقيق ⇒ إصلاح أدنى ⇒ إعادة قياس)، مُعلنة هنا وفي `RESULTS_B4.md` §0. لم يُضعَف أي اختبار/بوابة/عتبة؛ خرق HB4-2 الأول عولج بإصلاح السبب الجذري لا بتعديل التوقع.

## 5. التحقق

- شهود B4 الأربعة × مسارين × بناءين: `verify_b4_{debug,release}/rows.json` + البوابة التشغيلية `runtime_gate_{debug,release}/rows.json` (خرج صحيح، Accept، viol=0، unanchored بلا انجراف عن خام B0).
- أهداف الاختبار بعد إعادة صياغة المسامير: srp01_real_world 44/0/13 + ignored 13/0، p0b_index_lvalue 10/0، gate 211/211، lib 2056/0/7.
- السلسلة الكاملة مقابل الأساس الطازج قبل B4 (`271f9262`): **CHAIN_OK** — G2 137/9/0 بايت-مطابق + ledger مطابق؛ G3 146/0 بايت-مطابق (الفرق التاريخي الوحيد combined.sha=#53)؛ observable 16/107/23، json/mir drift=[] (249/247 ملفًا، أعداد مطابقة للأساس)؛ suite 260 هدف/4242 أخضر/43 ignored/17 أحمر **مجموعة الأسماء مطابقة** (بعد إعادة صياغة المسمار الخامس census وإعادة تشغيل طازج). مُجمّد في `RESULTS_B4.md` §4.
- تصحيحا أداة تقدير معلان (لا تضعيف): معيار observable صار «مطابقة عدد ما قبل B4 + drift فارغ» (لا 292 مفترضًا)، و`\b` على regex العدّادات (منع تطابق `red_cells` داخل `ignored_cells`).

## 6. الحدود

- هذا الإصلاح **لا يستهلك شكل 2** ولا يغلق التخطي الأجوف؛ `0 indexed stores checked` للكتابة الحقلية المفهرسة يبقى حتى B1.
- CAUTION قائمة؛ لا تصديق Arena/G7.