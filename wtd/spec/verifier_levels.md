# MIR Verifier Levels — مستويات التحقق

> كل مستوى يبني على ما قبله.  
> `--verify=all` يشغّل المستويات 1-5 بالترتيب.

---

## Level 1 — Structural (الهيكلي)

**الهدف:** التحقق من صحة هيكل MIR الأساسي.

| الفحص | الوصف |
|-------|-------|
| `check_blocks` | كل Block له id فريد، id == index في الـ Vec |
| `check_terminators` | كل Block له terminator واحد بالضبط |
| `check_targets` | كل Goto/SwitchInt/Call target ضمن `blocks.len()` |
| `check_locals` | كل local_id مستخدم < `locals.len()` |
| `check_entry` | `entry < blocks.len()` |
| `check_param_count` | `param_count <= locals.len()` |
| `check_storage` | StorageLive/StorageDead لـ Local موجود |

**الأخطاء:** كلها تمنع التجميع.  
**التعقيد:** `O(B + I)`

---

## Level 2 — Ownership (الملكية)

**الهدف:** التحقق من صحة النقل والاقتراض.

| الفحص | الوصف |
|-------|-------|
| `check_use_after_move` | لا يُستخدم متغير بعد نقله |
| `check_borrow_lifetimes` | الـ Borrow لا يعيش أكثر من الـ Owner |
| `check_mut_borrow_exclusivity` | لا يوجد mutable borrows متزامنة |
| `check_move_of_borrowed` | لا يُنقل متغير أثناء وجود Borrow نشط |

**الأخطاء:** تمنع التجميع.  
**التعقيد:** `O(B × L)` (L = عدد الـ Locals)

---

## Level 3 — SSA

**الهدف:** التحقق من صحة SSA form.

| الفحص | الوصف |
|-------|-------|
| `check_unique_defs` | كل Local يُعرف مرة واحدة فقط |
| `check_phi_dominance` | كل φ node في dominance frontier صحيح |
| `check_dominance` | كل use يسيطر عليها def (def dominates use) |
| `check_phi_args` | كل φ argument من سلف صحيح |

**الأخطاء:** تمنع التجميع (لأن الـ Optimizer يفترض SSA صحيح).  
**التعقيد:** `O(V + E)`

---

## Level 4 — Optimization (التحسين)

**الهدف:** التحقق من صحة افتراضات الـ Optimizer.

| الفحص | الوصف |
|-------|-------|
| `check_licm_assumptions` | التعليمات المنقولة بواسطة LICM لا تملك side effects |
| `check_gvn_assumptions` | الـ Value numbers متسقة |
| `check_invariant_code` | الكود المحدد كثابت في الحلقة هو فعلًا ثابت |
| `check_no_speculative_exec` | لم يتم نقل تعليمات إلى مسار لا يُنفذ دائماً |

**الأخطاء:** تحذيرات (قد تشير إلى Optimizer bug).  
**التعقيد:** `O(B × I)`

---

## Level 5 — Backend (الخلفية)

**الهدف:** التحقق من صحة الـ MIR قبل تحويله إلى LLVM IR.

| الفحص | الوصف |
|-------|-------|
| `check_llvm_compatible_types` | كل نوع MIR له تمثيل في LLVM |
| `check_no_unsupported_operations` | لا توجد تعليمات لا تدعمها LLVM |
| `check_call_convention` | استدعاءات الدوال تطابق التوقعات |
| `check_external_symbols` | الرموز الخارجية (FFI) صحيحة |

**الأخطاء:** تمنع التجميع.  
**التعقيد:** `O(B + T)` (T = types)

---

## ملخص المستويات

| المستوى | الاسم | `--verify=` | الأخطاء تمنع؟ |
|---------|------|-------------|---------------|
| 1 | Structural | `structural` | ✅ نعم |
| 2 | Ownership | `ownership` | ✅ نعم |
| 3 | SSA | `ssa` | ✅ نعم |
| 4 | Optimization | `optimization` | ❌ تحذير فقط |
| 5 | Backend | `backend` | ✅ نعم |

`--verify=all` = Levels 1–5  
`--verify=default` = Levels 1–2 (الافتراضي الحالي)
