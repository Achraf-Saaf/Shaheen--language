# AO-ARENA-UNANNOTATED-RETURN-VOID-01 (#182) — Void السجل يحجب دليل الاستنتاج الموجود فعلاً في المسار الساحي

**الحالة:** **مغلق بالقياس 2026-11-09** على الثنائي sha256 `c1ae4ccd81442199ffb77c13971e5deb3dbf1838e2ef92930a98d19f2a01ae04`.
**النطاق:** `src/arena_to_mir.rs` (~2182–2245)، ترتيب أولوية نوع الإرجاع للدالة غير المعنونة. هذا إغلاق لبقايا #135: القاعدة الموحّدة وُضعت، لكن فرع السجل كان يسبق الدليل فيحجبه.

---

## 1. الشاهد والدليل المباشر

`.temp/regress/genret.sha`:

```
دالة جمع(س, ص) {
    ارجع س + ص
}
اطبع_عدد(جمع(5, 3))
```

قبل الإصلاح: المسار الساحي يخفض الإرجاع `0` (نوع Void من السجل) بينما الافتراضي يطبع `8`.

مسبار مؤقت (`SHAHIN_TRACE_RET`، أُزيل بعد القياس) قاس السبب مباشرة:

```
[RET] "جمع" ann=false reg=Some(10) iv=Some(0) body=None final=Some(10)
```

أي: التعليق غائب، السجل يقول Void(10)، **يوجد** `inferred_return_typevar = Some(0)`، واستنتاج الجسم None (معاملات بلا أنواع). فرع السجل كان يُدرَج أولاً، ثم يحرس `if !contains_key` فرعَي الاستنتاج فلا يعملان أبداً.

## 2. الإصلاح — الدليل أولاً، السجل ملاذ أخير

الترتيب الجديد:

1. التعليق الصريح (`-> نوع`) — كما كان.
2. `inferred_return_typevar` (يُحل لاحقاً عبر `current_type_mapping`).
3. `infer_body_value_type`.
4. `lookup_function_id().sig.return_type` (Void للمحذوف) — **ملاذ أخير فقط**، لا يتقدّم على دليل موجود أبداً.

## 3. القياس بعد الإصلاح

| الشاهد | النتيجة |
|---|---|
| `genret.sha` على `--arena` | يطبع `8`؛ المسبار: `final=Some(14)` (النوع المحلول من TypeVar، لا Void 10) |
| `genret.sha` على legacy | يطبع `8` (لم يتغيّر) |
| ضابط Void الحقيقي `.temp/regress/voidfn.sha` (`نادِ(س)` بلا إرجاع قيمة) | المسارَان يطبعان `7`؛ المسبار: `body=Some(Void)` والنهائي يحترمها |
| `cargo test --test arena_unannotated_return` | الخلايا الخمس بما فيها `unannotated_void_body_stays_void` |

سجلات: `.temp/regress/genret.arena2.log`، `genret.legacy2.log`، `voidfn.arena.log`، `voidfn.legacy.log`.

الخلايا الدائمة: `tests/ao_nested_enum_fallthrough.rs` — `unannotated_value_return_is_not_void_on_both_routes` (يطبع 8) و`unannotated_no_value_return_stays_void_on_both_routes` (الضابط يطبع 7)، الهدف 5/5 على `c1ae4ccd`.

## 4. البقايا

لا بقايا مقاسة لهذه الشريحة. الدوال العامة تبقى قوالب للمونومورفية كما كانت (`is_semantically_generic` بعد هذا المقطع لم يتغيّر).