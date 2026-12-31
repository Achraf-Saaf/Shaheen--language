# AO-ARENA-MOVED-REFERENT-DEREF-SILENT-01 — the walk accepts a `(*م)` use after the referent was moved; only the gate/legacy refuse it

**Defect ID:** AO-ARENA-MOVED-REFERENT-DEREF-SILENT-01  
**Filing date:** 2026-11-06  
**Severity:** Capability gap (silent acceptance at lowering)  
**Witnesses:** `.temp/slice138/` (pending measurement)

> **تحديث 2026-11-07 — الفرضية الأصلية مَدْحُوضة بالشاهد الموسوم، والوثيقة مُعاد صياغتها.**
>
> قيس الشاهد `w_moved_deref.sha` (نسخة `عنصر: عدد`، كما هو في §2) ونسخة مملوكة `w_moved_deref_owned.sha` (نفس البرنامج بـ`عنصر: نص`) على الثنائي الحالي، المسارين:
>
> | الشاهد | Arena | Legacy | النتيجة |
> | --- | --- | --- | --- |
> | `عنصر: عدد` (Copy) | قبول، تشغيل صحيح rc=43 | قبول، rc=43 | **سلوك صحيح**: الحقل Copy لا يُنقل؛ «المتوقَّع رفضه» في §2 كان خطأ في الفرضية |
> | `عنصر: نص` (مملوك) | **رفض في المشي**: `[SH-UNI-WALK] verdict=reject`، تشخيص «الحقل 'عنصر' منقول ولا يمكن استخدامه (8:22)» | رفض `E30003` | **لا صمت**: المشي يرفض بنفسه؛ ادعاء «Arena Accept → emit MIR → run» **غير صحيح** |
>
> **الإجراء:** تُغلق الوثيقة كـ**مَدْحوضة على هذا الشاهد**. يبقى من #126 ما هو موثّق سابقاً فقط: residuals #125/#126 في مقياس الذاكرة الأصلي (استخدام `(*م)` بعد نقل المحلول عبر **استدعاء**، لا عبر نقل حقل) — وهذا الشكل **لم يُبرهن بشاهد بعد**؛ إن أراد المالك إغلاقه نهائياً يلزم شاهد ذلك الشكل تحديداً. الأدلة: `.temp/slice138/w_moved_deref*.now.out`.


---

## 1. Problem Statement

Arena's **ownership walk stage** incorrectly accepts a dereference use `(*م)` of a local whose value has already been moved out via a prior call or assignment. Legacy and the ownership gate **reject** this pattern with diagnostic code E20004 (use-after-move), but arena lowers it as OK → LLVM IR emitted → runtime crash or UB.

This is the **forward liveness** blind spot: arena tracks move facts at the moment they're emitted, but doesn't re-check liveness when a later use site appears. The bug was identified in task #124 (`AO-ARENA-DEREF-USE-LIVENESS-01`) and fixed via backward liveness question at forward use site — **but that fix didn't cover all cases**.

---

## 2. Witness Fixture

Create test fixture `.temp/slice138/w_moved_deref.sha`:

```shahin
// Program: moved-away field then deref
هيكل حاوية {
    عنصر: عدد,
}

دالة رئيسية() -> عدد {
    متغير ه = حاوية { عنصر: 42 }
    // Move 'عنصر' out into another variable
    متغير ن = ه.عنصر
    // Use the moved-away place via pointer — should be ERROR
    متغير ص = &ه.عنصر
    أرجع *ص + 1
}
```

**Expected verdict (all routes):** Reject with E20004 ("field accessed after move")  
**Current arena behavior:** Accept → emit MIR → run (dangerous!)  
**Current legacy/gate behavior:** Reject with proper diagnostic

---

## 3. Connection to #124 Fix

Task #124 (`AO-ARENA-DEREF-USE-LIVENESS-01`) fixed the case where arena rejected the **same local's own reuse** (`(*م) = (*م) + 1`). That fix used **backward liveness query**: at use site `U`, ask "is holder alive?" by walking backwards from U to definition.

But #124 didn't handle **cross-field moves** or **struct field escapes**. This defect remains open because arena's current liveness model tracks:
- ✅ Single local's move status
- ❌ Struct field escape effects
- ❌ Pointer-derived use-after-move chains

---

## 4. Implementation Plan

### **Phase 1: Extend liveness tracking to fields**
When `متغير ن = ه.عنصر` is typed:
```rust
// Current behavior: mark ه.عنصر as moved
arena.register_move(Place::Field(&ه, "عنصر"));

// Required: also mark *pointer derived from نفس الحقل*
// as invalid for future reads
if let Some(ptr_place) = derive_pointer_from_field(&ه, "عنصر") {
    arena.mark_ptr_invalid(ptr_place);
}
```

### **Phase 2: Add pointer-use validation at lowering**
In `arena_to_mir.rs`, before emitting `Load { ptr: مكان_نقطة }`:
```rust
if arena.is_ptr_invalid(مكان_نقطة) {
    return error!(E20004, "dereference through invalidated pointer");
}
```

### **Phase 3: Update ownership gate expectations**
Once fix lands, ensure gate report says:
```
[GATE-OBL] code=E20004 name=use-after-move status=Rejected
```

---

## 5. Contract for Closure (#126)

To close this defect:

1. **Measure witness** w_moved_deref.sha on CURRENT binary
   - Capture compile_rc, main_signature, runtime_behavior
2. **Implement Phase 1-3** above in src/
3. **Re-measure witness** — must now say Reject
4. **Verify no regression** in green corpus programs
5. **Update memory docs** with new liveness rules

---

## 6. Decision Pending

Owner must confirm:
- Is this defect #126 correct (not merged into something else)?
- Should implementation prioritize Phase 1 or alternative approach?

See also: #133 (shared-ref write authority), #134 (layout swallow)
