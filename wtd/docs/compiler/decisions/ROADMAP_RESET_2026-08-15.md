# Roadmap Reset — 2026-08-15 (إعادة ترتيب الخطة بناءً على الوضع الحالي)

> **الحالة:** معتمدة (قرار إداري من مالك المشروع، 2026-08-15).
> **المرجع:** هذا المستند **يفوق** جداول الـ roadmap التاريخية في `ROADMAP.md` (2026-08-07)
> و`shahin-dx-audit.md` في ترتيب الدورات — لا تُلغى تلك المستندات (تاريخية)، لكن أي قرار
> جديد يبدأ من هنا.
> **نقطة المرجع الزمنية:** شهادة الـ Ownership `R4-FINAL` بتاريخ 2026-08-15
> (`docs/compiler/r4-0-gap-analysis.md` §0.3 + `docs/compiler/r3-b-final-report.md` §13).

---

## 1. السياق: لماذا Reset الآن

- الـ Ownership **مجمّد رسميًا**: R3-B/R4/R5/R6/R7/R7.1/R8 كلها CLOSED،
  `cargo test --lib` = 1225/1225، كل مجموعات الملكية خضراء.
- **لا R9** — لا توجد فجوة ملكية مفتوحة بحسب الاختبارات الحالية، ولا يُنشأ عمل مصطنع
  لرقم في خطة قديمة.
- من هذه اللحظة، أي تعديل يمسّ Move/Copy/Borrow semantics **مباشرةً** = RFC/ADR جديد
  معتمد ثم baseline للاختبارات قبل أي تعديل. **لا إعادة فتح R4-FINAL تدريجيًا.**

## 2. القرار: فريقان متوازيان

```
                         SHAHIN
                           │
             ┌─────────────┴─────────────┐
             │                           │
       TEAM 1 — CORE               TEAM 2 — DX
             │                           │
      Compiler/Lang                 IDE/LSP
             │                           │
       Type System                 Diagnostics
       MIR                         Completion
       Traits                      Hover
       Generics                    Definition
       Stdlib                      References
       LLVM                        Rename
       Performance                 Formatting
             │                           │
             └─────────────┬─────────────┘
                           │
                     SHAHIN MVP
                           │
                    Public Demo
                           │
              University / Incubator
                           │
                    Funding / Company
```

## 3. الفريق الأول — Compiler / Language Core

| # | المسار | النطاق |
|---|--------|--------|
| 1 | Type system / semantic gaps | إغلاق فجوات الأنواع والـ semantic خارج الملكية |
| 2 | Traits / interfaces / generics | حسب roadmap المعتمدة (I9.4 تلميع، I11، إلخ) |
| 3 | MIR completeness & correctness | اكتمال MIR وسلامته |
| 4 | Diagnostics quality | جودة التشخيصات في الـ compiler نفسه |
| 5 | Standard library | بناء المكتبة القياسية |
| 6 | Code generation / LLVM | تحسين التوليد |
| 7 | Compiler performance | أداء المترجم |

**قاعدة التجميد:** أي تغيير يمسّ Move/Copy/Borrow semantics → RFC/ADR جديد.
الفريق الأول يعمل في: `semantic/MIR/stdlib/codegen`.

## 4. الفريق الثاني — Shahin IDE / DX

> البنية الأساسية قائمة: `Compiler → check_for_lsp() → AnalysisResult → ShahinWorkspace → LSP → VS Code`.
> DX-0 ✅ · DX-1 ✅ (ملفات `src/lsp/` موجودة، `check_for_lsp` في lib.rs:258).

| # | المرحلة | الوصف |
|---|---------|-------|
| DX-2 | **Diagnostics** | تشخيصات حيّة من الـ compiler الحقيقي عبر `analyze_document()` → `adapter.rs` → `unicode.rs` |
| DX-3 | Completion | إكمال الكود |
| DX-4 | Hover / type information | معلومات النوع |
| DX-5 | Go to Definition | الانتقال للتعريف |
| DX-6 | Find References | إيجاد المراجع |
| DX-7 | Rename | إعادة التسمية |
| DX-8 | Semantic Highlighting | تلوين دلالي |
| DX-9 | Formatting | تنسيق تلقائي |
| DX-10 | VS Code integration | دمج محرر VS Code |

**مبدأ DX-2 (التميّز لا التنفيذ):** التشخيصات جزء من تجربة اللغة، وتُكتب بالعربية.
مثال الهدف:

```
خطأ: استخدام المتغير «س» بعد نقله

السطر 7، العمود 12

المتغير «س» تم نقله هنا:
    ...

ولا يمكن استخدامه مرة أخرى هنا:
    ...

المساعدة:
    استخدم «نص_نسخ(س)» إذا كنت تريد نسخة.
```

## 5. 🇦🇪 Arabic Editing / RTL — P0 مستمر

**ليس feature في النهاية، بل شرطٌ عبر كل DX.** يُختبر من البداية على شيفرة حقيقية:

```
متغير س = 10
متغير ص = س + 5
اطبع(ص)
```

مع: cursor movement · selection · Home/End · arrows · backspace/delete · brackets ·
أرقام · خليط عربي/لاتيني · معاملات · معرفات عربية + إنجليزية · مواضع UTF-16 ·
أعمدة التشخيصات · مواضع الإكمال.

> RTL rendering/cursor/selection مسؤولية المحرر (VS Code/Monaco)؛ الـ LSP يرسل
> **logical ranges** فقط (راجع `shahin-dx-audit.md` §[!IMPORTANT] RTL).

## 6. حدود الفريقين — API contract

- الفريقان **لا يعدّلان نفس الطبقات بلا حدود**.
- Ownership: 🔒 **Frozen** (لا أحد يلمسه دون RFC/ADR).
- Team 2 يعمل فوق: `AnalysisResult → LSP → IDE` (يمس `src/lsp/`, `src/lsp_server.rs`,
  `src/lib.rs` كـ API عام).
- Team 1 يعمل في: `semantic/MIR/stdlib/codegen` وما سواها.
- **أي نقطة مشتركة تُعامل كـ API contract** — يُوثَّق العقد (مثل `check_for_lsp`,
  `AnalysisResult`) ولا يُكسَر دون توثيق.

## 7. معيار النجاح: Shahin MVP قابل للعرض

قبل أي حديث عن تمويل/شركة، يجب أن يجرب أي شخص اللغة خلال دقائق:

```
Install → VS Code Extension → new main.sha →
متغير اسم = "شاهين"
اطبع(اسم)
→ Run → Hello Shahin
```

ثم أمثلة ownership (نسخ `نص_نسخ`)، ثم enum (`نوع نتيجة { نجاح(عدد), فشل }`)، إلخ.

**المكونات:** Shahin compiler + VS Code extension + Arabic RTL editing + Diagnostics +
Completion + 20–30 مثالًا + توثيق + GitHub repository + Demo video.

**قاعدة:** إذا احتاج الزائر إلى فهم Cargo/Rust/compiler internals ليرى قيمة Shahin،
فمشكلتنا في الـ DX — وهذا الفريق الثاني موجود ليحلّها.

## 8. الـ Pitch الرسمي (للعرض الخارجي)

> **نعم:** "Shahin is a native Arabic programming language and toolchain designed to make
> systems programming accessible to Arabic-speaking developers, with a compiler, ownership
> safety model, LLVM backend, and native Arabic developer tooling."
>
> **لا:** "لغة برمجة عربية تشبه Rust."

| الأثر | الحالة |
|-------|--------|
| Compiler | ✅ |
| Ownership | ✅ (مجمّد 2026-08-15) |
| MIR | ✅ |
| LLVM | ✅ |
| LSP | ✅ |
| Arabic diagnostics | 🔜 DX-2 |
| IDE | 🔜 |
| VS Code | 🔜 |

## 9. الحالة الإجرائية

- **المُنفَّذ حتى الآن (2026-08-15):** شهادة الـ Ownership (وثيقتان محدّثتان + بوابات موقّعة
  + كل ملفات الاختبار الجديدة staged).
- **التتبع:** `src/lsp/` (وحدة DX-1) ستُسجَّل في git ضمن هذه الجولة — يبقى `probe_*`
  غير متتبع عمدًا.
- **الدورة القادمة:** DX-2 (Diagnostics) + مسارات الفريق الأول بالتوازي — تبدأ من
  `src/lsp/adapter.rs` و`unicode.rs` و`lsp_server.rs`.
