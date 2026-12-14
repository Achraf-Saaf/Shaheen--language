# AO-LAYOUT-CALL-SWALLOW-02 — a call expression `(...)` without preceding statement termination swallows into prior expression

**Defect ID:** AO-LAYOUT-CALL-SWALLOW-02  
**Filing date:** 2026-11-06  
**Severity:** Capability gap (silent lowering)  
**Relation:** Follows from #134 (#125 sibling defect)

---

## 1. Problem Statement

When a function call expression `اسم_دالة(المعاملات)` appears immediately after another expression on the same logical line (without semicolon or newline as separator), the parser incorrectly merges them into a single AST node: `(أ)(ب)` → "call result of أ, then called with ب".

This is **different from w3.sha** because here we're dealing with **call expressions**, not deref stores. The witness below demonstrates:

```shahin
متغير ف = 5 اطبع(ف)  // Should be TWO statements
```

Expected parsing:
1. `متغير ف = 5` — variable declaration
2. `اطبع(ف)` — call statement

Actual parsing (before fix):
- Single expression: `(متغير ف = 5 اطبع(ف))` → garbage compilation result

---

## 2. Witness Fixture — **مقاس 2026-11-06: الفرضية مدحوضة بهذا الشاهد**

الشاهد `.temp/slice138/w_call_shafera.sha` (أُنشئ وقِيس على الثنائي الحالي، المسارين):

```shahin
// Two statements without semicolon
دالة رئيسية() -> عدد {
    متغير ص = 7 اطبع(ص)
    أرجع ص
}
```

**القياس الفعلي:**

| البند | Arena | Legacy |
| --- | --- | --- |
| التحليل النحوي | نجاح — AST يحتوي `VarStatement` **و**`PrintStatement` منفصلتين | نجاح — نفس البنية |
| الترجمة والتشغيل | نجاح، exit 7 (= قيمة `ص` الصحيحة) | نجاح، exit 7 |
| «الدمج» المزعوم | **لا يحدث** في هذا الشاهد | **لا يحدث** |

**الاستنتاج:** هذا الشاهد **لا يُظهر** عيب الابتلاع. إمّا أن العيب محصور في أشكال أخرى (مثل شاهد w3/w5 الخاص بـ#134 مع `*` و`(` في بداية السطر)، أو أن الفرضية تحتاج إعادة صياغة. **لا يُستخدم هذا الشاهد أساساً لقرار Layout** حتى يُقاس الشكل الذي يبتلع فعلاً.

**ملاحظة صدق:** النص الأصلي لهذا القسم («Actual parsing: single expression → garbage») كان **افتراضاً غير مقاس** وسُحب.

---

## 3. Connection to #134

Same root cause: **statement boundary detection relies too heavily on explicit `;` tokens**. Both defects should be fixed together via Option A/B/C above.

---

## 4. Decision Pending

See §7 of `AO-LAYOUT-CALL-SWALLOW-01.md` — owner selection required.
