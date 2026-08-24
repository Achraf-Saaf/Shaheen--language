# 🎯 المرحلة 4 — الفَزّ الشامل (Fuzzing) — تفاصيل تنفيذية

> **الهدف:** إخضاع المترجم لملايين البرامج العشوائية — والبقاء صامدًا: 0 Crash / 0 Panic / 0 Hang.

---

## 🔀 خط الأنابيب (Pipeline)

```
┌─────────────┐    ┌─────────────┐    ┌─────────────┐    ┌─────────────┐    ┌─────────────┐
│   Parser    │ →  │  Semantic   │ →  │    MIR      │ →  │   LLVM IR   │ →  │   Runtime   │
│   Fuzzer    │    │   Fuzzer    │    │   Fuzzer    │    │   Fuzzer    │    │   Fuzzer    │
└─────────────┘    └─────────────┘    └─────────────┘    └─────────────┘    └─────────────┘
   كود مصدري          AST عشوائي        MIR عشوائي        IR عشوائي          برامج قابلة
   عشوائي                                                                للتنفيذ
```

---

## 4.1 توسيع مولد البرامج العشوائية (`src/fuzzer.rs`)

### الوضع الحالي
- يولد: متغيرات، تعيينات، if/else، for/while، اطبع، أعد
- تعبيرات: عمليات ثنائية، prefix، استدعاءات، struct literals، field access، method call، index، if-expr، arrays

### الميزات المفقودة (تُضاف)
| الميزة | الحالة |
|--------|--------|
| Generics (أنواع عامة) | ⚪ |
| Traits / Impl | ⚪ |
| References / Borrows | ⚪ |
| Closures (إغلاقات) | ⚪ |
| Nested Structs | ⚪ |
| Nested Arrays | ⚪ |
| Recursive Functions | ⚪ |
| Enum + Match | ⚪ |
| String Operations | ⚪ |
| Import/Extern | ⚪ |

### استراتيجية التوليد
- **نموذج النمو (Growth Model):** ابدأ ببرنامج صغير ثم أضف بنى عشوائيًا
- **نموذج التشويه (Mutation Model):** خذ برنامجًا صحيحًا وحوّر أحرفًا/بنى
- **حدود العمق:** عمق 4-6 لمنع انفجار الحجم
- **ميزان الصحة:** ~50% برامج صحيحة (تصل لنهاية الأنبوب) + ~50% خاطئة (تختبر التشخيص)

---

## 4.2 الفَزّ المتخصص لكل مرحلة

### Parser Fuzzer
- مدخلات: تسلسلات أحرف عشوائية (بما فيها Unicode/Arabic)
- يراقب: انهيار `Lexer` / `Parser`
- يجب ألا يحدث Panic أبدًا — فقط أخطاء نحوية

### Semantic Fuzzer
- مدخلات: AST عشوائي (عبر `ast.rs` / `ast_arena`)
- يراقب: انهيار `SemanticAnalyzer` / `SemanticArena`
- يجب أن ينتج أخطاء دلالية منظمة — لا Panic

### MIR Fuzzer
- مدخلات: MIR عشوائي (عبر `mir.rs` + `mir_validator.rs`)
- يراقب: انهيار `ast_to_mir` / `arena_to_mir` / `mir_to_ir`
- يراقب: MIR غير صالح (عبر `mir_validator`)

### LLVM IR Fuzzer
- مدخلات: LLVM IR عشوائي (ناتج `mir_to_ir` المُشوَّه)
- يراقب: انهيار مولّد IR / فشل تجميع LLVM
- يراقب: IR غير صالح (عبر `ir_validator` الجديد)

### Runtime Fuzzer
- مدخلات: برامج صحيحة قابلة للتنفيذ
- يراقب: انهيار الكود المُنفَّذ (Segfault، UB)
- يراقب: Hang (تعليق بلا نهاية) — عبر timeout

---

## 4.3 إعداد التقارير

### `fuzz/reports/`
| الملف | المحتوى |
|-------|---------|
| `crashes/` | كل برنامج يسبب انهيارًا (كامل المصدر) |
| `summary.json` | إحصائيات: عدد التكرارات، الانهيارات لكل مرحلة |
| `panic_corpus/` | برامج تسبب Panic |
| `invalid_ir_corpus/` | برامج تنتج IR غير صالح |
| `hang_corpus/` | برامج تسبب تعليقًا |

### تصنيف الانهيارات
| المرحلة | المعرّف |
|---------|---------|
| Parser | `CRASH-PARSER-001` |
| Semantic | `CRASH-SEMANTIC-001` |
| MIR | `CRASH-MIR-001` |
| LLVM IR | `CRASH-LLVM-001` |
| Runtime | `CRASH-RUNTIME-001` |

---

## 4.4 معمارية التنفيذ

### خياران
1. **داخل عملية المترجم:** `catch_unwind` حول كل مرحلة (موجود جزئيًا في `test_compile`)
2. **عمليات منفصلة:** لكل برنامج — تشغيل `shahin file.sha` في عملية فرعية مع timeout (يلتقط Hang و Segfault)

> **الموصى به:** الخيار 2 للـ Runtime/Parser Fuzzer (يلتقط Segfault + Hang)،
> والخيار 1 للـ Semantic/MIR/LLVM (أسرع).

---

## 4.5 التكامل مع الأدوات الحالية

### `tests/lang_validation/fuzz.rs`
- موجود لكنه يختبر 50 برنامجًا فقط
- **توسيع:** ربطه بـ `fuzzer::run_fuzz_with_options` مع عدد كبير

### `fuzz/mini_fuzz.sh`
- سكربت shell موجود — ربطه بالثنائي المُجمَّع

---

## ✅ معايير النجاح الصارمة

```text
0 Crashes   ← مع 1,000,000+ برنامج عشوائي
0 Panics    ← مع 1,000,000+ برنامج عشوائي
0 Hangs     ← مع 1,000,000+ برنامج عشوائي
0 Invalid IR ← مع 1,000,000+ برنامج عشوائي
```

---

## 📈 لوحة تتبع الفَزّ

| الفَزّ | الحالة | الانهيارات |
|--------|--------|------------|
| Parser | ⚪ | — |
| Semantic | ⚪ | — |
| MIR | ⚪ | — |
| LLVM IR | ⚪ | — |
| Runtime | ⚪ | — |

