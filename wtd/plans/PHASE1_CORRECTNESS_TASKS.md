# 🎯 المرحلة 1 — الصحة (Correctness) — تفاصيل تنفيذية

> **الهدف:** أي برنامج صحيح يترجم بنجاح، ينتج MIR/LLVM IR صالحًا، ويعطي نفس النتيجة دائمًا.

---

## 1.1 القضاء على ICE (46 → 0)

### التصنيف (من `compiler_kpi_week1.md`)
| الأولوية | العدد | الوصف |
|----------|-------|--------|
| P0 | 8 | Compiler Crash — ينهار المترجم |
| P1 | 5 | Wrong LLVM Output — ناتج LLVM خاطئ |
| P2 | 12 | Wrong Diagnostic — تشخيص خاطئ |
| P3 | 15 | Impossible State — حالة مستحيلة |
| P4 | 6 | Developer Assertion — تأكيد مطوّر |

### منهجية الحل
1. **إعادة الإنتاج:** لكل ICE، أنشئ برنامج `tests/ice/ice_NNN.sha` يعيد إنتاجه
2. **تحديد الجذر:** حدد المرحلة (Parser/Semantic/MIR/LLVM) التي تنفجر
3. **الإصلاح:** اجعل المسار يعيد خطأً منظمًا بدلًا من الانهيار
4. **الانحدار:** أضف اختبارًا يضمن عدم عودة الـ ICE
5. **التوثيق:** سجّل في `plans/ICE_RESOLUTIONS.md`

### الملفات الحرجة (من `quality_report.json`)
- `src/convert.rs` — 11 panic مكشوف (خطورة Critical)
- `src/normalizer.rs` — 2 panic ("Unsupported statement/expression type")
- `src/parser.rs:2542` — `panic!("parser had errors")`
- `src/semantic_arena.rs` — 2 panic (Expected Number type)
- `src/ownership.rs:5012` — `panic!("Expected PartiallyMoved state")`
- `src/pass_manager/manager.rs` — 3 panic (Pipeline/Pass not found)

---

## 1.2 القضاء على unwrap/expect/panic في الإنتاج (199 → 0)

### الإحصاء الحالي
| النوع | العدد | التصنيف (من `panic_audit.json`) |
|-------|-------|----------------------------------|
| unwrap | 173 | Semantic:67, MIR:34, Parser:23, Arena:18, Invariants:15, CLI:8, Tests:45, Other:5 |
| expect | 17 | — |
| panic! | 9 | — |

### خطة المعالجة بالتصنيف
| التصنيف | الإجراء |
|---------|---------|
| Tests (45) | تُترك (اختبارات) لكن تحويلها إلى `assert!` أوضح |
| CLI (8) | رسالة خطأ للمستخدم + exit code |
| Parser/Semantic/MIR/LLVM | تحويلها إلى **خطأ منظم** مع سبان |
| Invariants (15) | تحويلها إلى ICE منظم مع سياق كامل |
| Arena (18) | `expect` مع وصف السياق + فحص سلامة مسبق |
| Other (5) | مراجعة يدوية |

### القاعدة الذهبية
> كل `unwrap()` في مسار الإنتاج يجب أن يكون مسبوقًا بفحص يضمن عدم فشله،
> أو يُستبدل بمعالجة خطأ صريحة (`?` / `match` / خطأ منظم).

---

## 1.3 إصلاح الاختبارات الفاشلة (89 اختبار)

### الخطوات
1. تشغيل `cargo test` لحصر الـ 89 فشلًا
2. تصنيف كل فشل:
   - **انحدار حقيقي** → إصلاح المترجم
   - **اختبار قديم** (يختبر سلوكًا تغيّر) → تحديث الاختبار
   - **حالة حدية** → توثيقها كميزة/خطأ
3. أولوية الإصلاح: الانحدارات الحقيقية أولًا

---

## 1.4 توسيع MIR Validator

### تنظيف فوري
- **`src/mir_validator.rs`:** إزالة `println!("DEBUG: ...")` من `check_values_defined_before_use` (أسطر 357، 360، 378، 387) — المخرجات المطبوعة في مسار الإنتاج ممنوعة

### فحوصات جديدة (ترقية من تحذير → خطأ)
| الفحص | الحالي | المطلوب |
|-------|--------|---------|
| كتلة بلا Terminator | — | خطأ |
| تعليمات بعد Return | تجاهل | خطأ |
| StorageLive/Dead لكل مسار | عداد إجمالي | تحليل مسارات |
| كتلة دخول غير موجودة | خطأ | ✅ موجود |
| SwitchInt بلا أهداف | خطأ | ✅ موجود |

### فحوصات إضافية
- [ ] كل BasicBlock ينتهي بـ Terminator
- [ ] لا توجد كتلة يتيمة (لا تعليمات بعد Return/Unreachable)
- [ ] معرفات الكتل فريدة ومتجاورة (ترقية التحذير إلى خطأ)
- [ ] StorageLive/StorageDead متوازنة في **كل مسار** (CFG-sensitive)

---

## 1.5 LLVM IR Validator (جديد)

### إنشاء `src/ir_validator.rs`
فحوصات أساسية:
- [ ] جميع الدوال معرفة قبل الاستخدام
- [ ] جميع المتغيرات معرفة قبل الاستخدام (`%x` قبل التعريف)
- [ ] جميع الأنواع صالحة (عدد/منطقي/نص/مؤشر/هيكل)
- [ ] جميع التعليمات صالحة (`load/store/call/br/ret/...`)
- [ ] جميع الإحالات (basic blocks) صالحة
- [ ] جميع الثوابت والسلاسل صالحة
- [ ] عدم وجود تعليمات بعد `ret`/`br` (block terminators)

### الدمج
- استدعاء `validate_llvm_ir()` بعد `generate_ir_from_mir()` في مسار التجميع
- في وضع الفَزّ: أي IR غير صالح يُعتبر انهيارًا

---

## 1.6 المصداقية (Determinism) — التوسيع

### فحوصات جديدة في `src/determinism.rs`
- [ ] Token Hash (بعد الـ Lexer)
- [ ] Source Hash ✅ (موجود)
- [ ] AST Hash ✅ (موجود)
- [ ] Normalized AST Hash ✅ (موجود)
- [ ] Semantic Hash ✅ (موجود)
- [ ] MIR Hash ✅ (موجود)
- [ ] Optimized MIR Hash ✅ (موجود)
- [ ] LLVM IR Hash ✅ (موجود)

### اختبارات التزامن
- [ ] ترجمة متوازية بعدد خيوط مختلف → نفس النتيجة
- [ ] ترجمة متوازية بعدد ملفات مختلف → نفس النتيجة
- [ ] ترجمة متوازية بعدد وحدات مختلف → نفس النتيجة

### اختبارات الترجمة المتزايدة
- [ ] تعديل صغير → إعادة ترجمة → نفس النتيجة
- [ ] تعديل كبير → إعادة ترجمة → نفس النتيجة
- [ ] تعديلات متعددة → إعادة ترجمة → نفس النتيجة

---

## 📦 مخرجات المرحلة 1

| المخرج | الملف |
|--------|-------|
| قائمة ICE المُحلَّة | `plans/ICE_RESOLUTIONS.md` |
| مجموعة اختبارات ICE | `tests/ice/*.sha` |
| IR Validator | `src/ir_validator.rs` |
| MIR Validator موسّع | `src/mir_validator.rs` |
| Determinism موسّع | `src/determinism.rs` |

---

## ✅ معايير القبول

```
0 crashes مع كود صحيح
0 invalid MIR مع كود صحيح
0 invalid LLVM IR مع كود صحيح
0 UB مع كود صحيح
100% deterministic output
689/689 اختبار ناجح
```

