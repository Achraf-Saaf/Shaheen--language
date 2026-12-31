# عقد التشخيص D-2 — جدول الهوية البنيوية الثابتة

**رقم العقد:** SH-UNIFICATION-01-D2-DIAGNOSTIC-IDENTITY-CONTRACT  
**التاريخ:** 2026-11-06  
**الحالة:** ✅ `CONTRACT ESTABLISHED` (المرحلة 1 مُنجزة)  
**القرار الحاكم:** D-2 — «هوية التشخيص بنيوية وثابتة، لا تُستنتج من نص الرسالة»

---

## 1. المبدأ الحاكم

**الهوية ثابتة. النص متغيّر.**

| البُعد | ثابت؟ | ملاحظة |
|--------|-------|--------|
| `code` (`E1xxxx` / `E2xxxx` / `E3xxxx`) | ✅ **ثابت** | لا يتغيّر أبداً؛ هو المفتاح |
| `message_key` (مثل `illegal-token`) | ✅ **ثابت** | ASCII، مستقل عن اللغة |
| نص الرسالة العربي | ❌ متغيّر | صياغة قابلة للتحسين دون تغيير الهوية |
| `span` (byte offsets) | متغيّر | يعتمد على البرنامج، لا على الهوية |

**قاعدة القبول:** أي اختبار يتحقق من الهوية يفحص `code` + `message_key`، **لا** نص الرسالة.

---

## 2. مساحات الترميز (render spaces)

المصدر الحقيقي: `src/diagnostic.rs:123-139` — `ErrorCode::as_str()`.

| الفئة | البادئة | النطاق | الملف |
|-------|---------|--------|-------|
| `Parser` | `E1` | `E10001`–`E19999` | `src/parser.rs` |
| `Semantic` / `Type` | `E2` | `E20001`–`E29999` | `src/semantic/` |
| `Ownership` / `Borrow` / `Lifetime` | `E3` | `E30001`–`E39999` | `src/nll.rs`, `src/semantic/` |
| `MIR` / `SSA` / `Optimization` | `E4` | `E40001`–`E49999` | — |
| `Backend` | `E5` | `E50001`–`E59999` | — |
| `Lint` | `W1` | `W10001`–`W19999` | — |
| `Compiler` | `C1` | `C10001`–`C19999` | — |

**ملاحظة بنيوية:** `ErrorCode::parser(n)` تُنتج `E1` + `{:04}` من `n`. لذا `parser(1)` = `E10001`، و`parser(5)` = `E10005`.

---

## 3. جدول الرموز النحوية (E1xxxx) — المصدر: `src/parser.rs`

| الرمز | `message_key` | الرسالة العربية | الموضع | الحالة |
|-------|----------------|------------------|--------|--------|
| `E10001` | `syntax-error` | (متغيّر — رسالة عامة) | بداية التوكن الحالي | ✅ مُطبَّق (`parser.rs:228`) |
| `E10002` | `illegal-token` | «لا يوجد معرب بادئ للرمز …» | بداية التوكن | ✅ مُطبَّق (`parser.rs:269`) |
| `E10003` | `unclosed-block` | «قوس إغلاق '}' مفقود للكتلة المفتوحة عند هذا الموضع» | **قوس الفتح `{`** (D-1) | ✅ مُطبَّق (`parser.rs:2025`) |
| `E10004` | — | — | — | 🔒 **محجوز لـ D-7** (القوس الزائد، خارج النطاق) |
| **`E10005`** | **`missing-statement-separator`** | «عبارة غير منتهية: يُتوقع ';' أو '}' قبل …» | **بداية التوكن التالي** | ⏳ **مُخصَّص — عقد #134** |
| `E10006`–`E19999` | — | — | — | 🆓 متاح |

### 3.1 تخصيص `E10005` (عقد #134)

**المصدر المُقرر:** `src/parser.rs` — `Parser::push_diagnostic_at`.  
**الشرط:** عبارة تنتهي دون `;` / `}` / EOF / بداية تعريف، والتوكن التالي يبدأ تعبيراً جديداً.  
**الموضع (D-3):** `cur_token_start`/`cur_token_end` + `cur_token_line`/`cur_token_column` — **ممنوع** أي `(line, 1)` مُختلق.

---

## 4. جدول الرموز الدلالية (E2xxxx) — المصدر: `src/diagnostic.rs:error_codes`

| الرمز | الثابت | المعنى | الحالة |
|-------|--------|--------|--------|
| `E20001` | `SEM_UNDEFINED_VARIABLE` | متغير غير معرّف | ✅ |
| `E20002` | `SEM_ALREADY_DEFINED` | معرّف مسبقاً | ✅ |
| `E20003` | `SEM_TYPE_MISMATCH` | عدم تطابق نوع | ✅ |
| `E20004` | `SEM_INVALID_OPERATION` | عملية غير صالحة | ✅ |
| `E20005` | `SEM_INVALID_ARGUMENT` | معامل غير صالح | ✅ |
| `E20006` | `SEM_RETURN_OUTSIDE_FUNCTION` | `أرجع` خارج دالة | ✅ |
| `E20007` | `SEM_INVALID_BREAK` | `توقف` غير صالح | ✅ |
| `E20008` | `SEM_INVALID_CONTINUE` | `استمر` غير صالح | ✅ |
| `E20009` | `SEM_MISSING_RETURN_VALUE` | قيمة إرجاع ناقصة | ✅ |
| `E20010` | `SEM_INVALID_FUNCTION_CALL` | استدعاء غير صالح | ✅ |
| `E20011` | `SEM_INVALID_SWITCH` | `حسب` غير صالح | ✅ |
| `E20012` | `SEM_DUPLICATE_CASE` | حالة مكررة | ✅ |
| `E20013` | `SEM_DUPLICATE_IMPL` | `تنفيذ` مكرر | ✅ |
| `E20014` | `SEM_UNKNOWN_FUNCTION` | دالة غير معروفة | ✅ |
| `E20018` | `SEM_GENERIC_INFERENCE` | استنتاج نوع عام فاشل | ✅ |
| `E20020`–`E20023` | `OBJECT_SAFETY_*` | أمان الكائن | ✅ |
| `E20024` | `SEM_UNSUPPORTED_STDLIB` | stdlib غير مدعوم | ✅ |
| `E20025` | `SEM_UNSUPPORTED_ASYNC` | async غير مدعوم | ✅ |

---

## 5. جدول رموز الملكية (E3xxxx) — المصدر: `src/diagnostic.rs` + `src/nll.rs`

| الرمز | الثابت | المعنى | المصدر |
|-------|--------|--------|--------|
| `E30001` | `OWN_CANNOT_MOVE` | النقل غير مسموح | `diagnostic.rs:484` |
| `E30002` | `OWN_CANNOT_BORROW` | الاقتراض غير مسموح | `diagnostic.rs:485` |
| **`E30003`** | `OWN_USE_AFTER_MOVE` | **استخدام بعد نقل** | `diagnostic.rs:486`، `nll.rs:2338` |
| `E30004` | `OWN_CANNOT_DEREFERENCE` | تفريغ غير مسموح | `diagnostic.rs:487` |
| `E30005` | `OWN_INVALID_TYPE_CAST` | تحويل نوع غير صالح | `diagnostic.rs:488` |
| `E30006` | `OWN_OPTIONAL_UNWRAP_REQUIRED` | فك اختياري مطلوب | `diagnostic.rs:489` |
| `E30007` | `OWN_INVALID_INDEX` | فهرسة غير صالحة | `diagnostic.rs:490` |
| `E30008` | `OWN_INDEX_OUT_OF_BOUNDS` | فهرسة خارج الحدود | `diagnostic.rs:491` |
| `E30009` | `OWN_DIVISION_BY_ZERO` | قسمة على صفر | `diagnostic.rs:492` |
| `E30010` | `OWN_MISSING_SIGNATURE` | توقيع ملكية مفقود | `diagnostic.rs:501` |
| `E30011` | `OWN_FFI_ABI_MISMATCH` | عدم تطابق ABI | `diagnostic.rs:508` |
| `E30012` | `OWN_UNSUPPORTED_ASSIGNMENT_TARGET` | هدف إسناد غير مدعوم | `diagnostic.rs:514` |
| `E30013`–`E39999` | — | — | 🆓 متاح |

### 5.1 `E30012` — ملاحظة قياس 2026-11-06

`E30012` يُصدر من `src/semantic/mod.rs:6889` عبر `unsupported_assignment_target`، ويُعرض بصيغة `[errorE30012]`. **مقيس على w4/legacy فقط** — المسار النحوي التقليدي يُرفض قبل الوصول إلى «عبارتان بلا فاصل».

---

## 6. رموز البوابة (OGA-*) — ليست `E1xxxx`

البوابة تُصدر رموزاً نصية بصيغة `OGA-<NAME>` في `GateDiagnostic.code` (`ownership_gate.rs:503-510`). **هذه ليست رموز `E1xxxx`** — هي مفتاح ثابت آخر في مساحة مختلفة.

| الرمز | المعنى | المصدر |
|-------|--------|--------|
| `OGA-PROV` | سلسلة الإسناد (provenance) | `ownership_gate.rs` |
| `OGA-07` | تحقق اقتراض MIR | `ownership_gate.rs:6860` |
| `OGA-UAM` | استخدام بعد نقل (بوابة) | `ownership_gate.rs:4791` |
| `OGA-MOVE` | تصنيف النقل | `ownership_gate.rs:5113` |
| `OGA-BORROW` | تحقق الاقتراض | `ownership_gate.rs:5547` |
| `OGA-NLL` | تحقق NLL | `ownership_gate.rs:5959` |
| `OGA-DROP` | جدولة الإتلاف | `ownership_gate.rs:6051` |
| `OGA-DBLFREE` | تحقق الإتلاف المزدوج | `ownership_gate.rs:6648` |

**قاعدة D-2:** رموز `OGA-*` تُعامل كهوية ثابتة مثل `E*`. لا تُترجم ولا تُعاد صياغتها.

---

## 7. رموز مُقترحة (بانتظار عقود التنفيذ)

| الرمز | `message_key` | المعنى | العقد |
|-------|----------------|--------|-------|
| `E10005` | `missing-statement-separator` | فاصل عبارة مفقود | CONTRACT-134-125 |
| `OGA-DEREF-STORE-SHARED-REF` | — | كتابة عبر مرجع مشترك | CONTRACT-133 |
| `OGA-DEREF-USE-AFTER-MOVE` | — | تفريغ مؤشر لموضع منقول | CONTRACT-126 |

**ملاحظة:** رموز `OGA-*` الجديدة تتبع نمط `OGA-<CATEGORY>-<DETAIL>` المستقر في البوابة.

---

## 8. قواعد إضافة رمز جديد (D-2)

1. **اختر الفئة الصحيحة** — النحوي `E1`، الدلالي `E2`، الملكية `E3`. عيب نحوي لا يصبح `E3` لأنه يظهر في سياق ملكية.
2. **اختر الرقم الحر التالي** في نطاق الفئة (تحقق من `diagnostic.rs` و`parser.rs`).
3. **ثبّت `message_key`** — ASCII، kebab-case، لا يتغيّر بعد الدمج.
4. **اكتب النص العربي** — قابل للتغيير لاحقاً دون مساس بالهوية.
5. **أضف الاختبار** الذي يفحص `code` + `message_key` **فقط**.
6. **لا تختلق موضعاً** — استخدم `SourceSpan` الحقيقي (D-3).

---

## 9. التحقق (Verification)

### 9.1 حالة التطبيق — مقيسة

| البند | الدليل | الحالة |
|-------|--------|--------|
| `ParseDiagnostic` موجود | `src/parser.rs:28-35` | ✅ |
| `E10001`/`E10002`/`E10003` مُطبَّقة | `parser.rs:228/269/2025` | ✅ |
| `ErrorCode::as_str` يوفر البادئة | `diagnostic.rs:123-139` | ✅ |
| `E10005` مُخصَّص | هذا المستند §3 | ✅ مُخصَّص، ⏳ غير مُطبَّق |
| اختبار هوية عبر الواجهات | — | ⏳ **لم يُكتب** |

### 9.2 ما لم يُثبت بعد

- **لا اختبار** يثبت أن CLI / LSP / Library يعرضون نفس `code` لنفس الخطأ.
- **لا جدول مركزي مُوحَّد** في الكود — الرموز موزعة بين `parser.rs` (نصوص) و`diagnostic.rs` (ثوابت).

---

## 10. معايير الإغلاق (Phase 1)

- [x] جدول الرموز موثّق (§3–§7)
- [x] قواعد إضافة رمز مكتوبة (§8)
- [ ] `E10005` مُطبَّق في `parser.rs` (بعد تصريح #134)
- [ ] اختبار `diag_identity_across_interfaces` أخضر
- [ ] لا نص عربي يُستخدم كهوية في أي اختبار

---

**المرجع:** [`SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md`](SH-UNIFICATION-01-PHASE4-DECISIONS-WAITING.md) §0 (D-2)
