# Specification History — تاريخ المواصفات

> هذا الملف يوثق **التاريخ الكامل** لكل SPEC في لغة شاهين.
>
> لكل SPEC:
> - `Introduced` — أول إصدار ظهرت فيه الميزة
> - `Last Certified` — آخر إصدار تم فيه اعتماد الميزة
> - `Changelog` — قائمة التغييرات منذ الإصدار الأول
>
> آخر تحديث: 2026-08-07

---

## SPEC-001 — Variables (المتغيرات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 (Partial — compound ops, shadowing, const pending) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | `متغير` declaration, reassignment, type annotation |
| v0.1 | `ثابت` const keyword (parse only, semantic pending) |
| v0.1 | Compound assignment `+= -= *= /=` (parse only, semantic pending) |

---

## SPEC-002 — Functions (الدوال)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Function definition `دالة <name>(<params>) { <body> }` |
| v0.1 | Return type annotation `-> <type>` |
| v0.1 | Function calls with arguments |
| v0.1 | Recursion support |
| v0.1 | Method syntax `دالة <name>#<method>(ذات)` |

---

## SPEC-003 — Control Flow (التحكم بالتدفق)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | `إذا`/`وإلا` conditional branches |
| v0.1 | `ارجع` return statement |
| v0.1 | If as expression |
| v0.1 | Nested conditionals |

---

## SPEC-004 — Operators (العوامل)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Arithmetic: `+ - * / %` |
| v0.1 | Comparison: `== != < > <= >=` |
| v0.1 | Logical: `&&` `||` `!` — Arabic: `و` `أو` `ليس` |
| v0.1 | Bitwise: `&` `|` `^` `~` |
| v0.1 | Precedence parsing with parentheses |
| 2026-08-07 | **RC2 — عقد `+` الموقّع** (spec/03_operators.md): `عدد+عدد→عدد`، `نص+نص→نص` (ربط)؛ أي مزج آخر **خطأ تجميع**؛ لا تحويلات ضمنية؛ `مصفوفة+مصفوفة` مؤجل؛ لا overload للمشغّلات |

---

## SPEC-005 — Loops (الحلقات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | `بينما` loop |
| v0.1 | `لكل` range loop |
| v0.1 | `اكسر` break |
| v0.1 | `اكبر` continue |
| v0.1 | Nested loops |

---

## SPEC-006 — Structs (الهياكل)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 (Partial — impl block pending) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Struct definition `هيكل <name> { <field>: <type>, ... }` |
| v0.1 | Struct literal `{ <field>: <value>, ... }` |
| v0.1 | Field access `.` |
| v0.1 | Impl block `تنفيذ <name> { ... }` (parse only, semantic pending) |

---

## SPEC-007 — Enums (الأنواع المعدودة)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Enum definition `نوع <name> { <variant>, ... }` |
| v0.1 | Discriminant expressions `= <expr>` |
| v0.1 | Variant access `<name>::<variant>` |

---

## SPEC-008 — Strings (النصوص)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | String literals `"..."` |
| v0.1 | String concatenation `+` |
| v0.1 | Unicode, Arabic RTL, emoji support |

---

## SPEC-009 — Arrays (المصفوفات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Array literal `[<expr>, ...]` |
| v0.1 | Index access `<expr>[<index>]` |
| v0.1 | Index assignment `[<index>] = <expr>` |
| v0.1 | Nested arrays |

---

## SPEC-010 — Ownership (الملكية)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.9 (Current — Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Basic ownership: Copy vs Move, borrow `&` |
| v0.1 | Mutable borrow `&م` |
| v0.6 | Dereference `*` |
| v0.8 | NLL (Non-Lexical Lifetimes) — `src/nll.rs` |
| v0.9 | Closure capture analysis — `src/closure_capture.rs` |
| v0.9 | Ownership Signature Validator |

---

## SPEC-011 — Closures (الإغلاقات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | v0.9 (Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Basic closure syntax `\|<params>\| { <body> }` |
| v0.7 | Capture by reference (default) |
| v0.9 | Capture by value (`نقل` keyword), closure capture analysis |

---

## SPEC-012 — Error Handling (معالجة الأخطاء)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | `حاول`/`امسك` syntax |
| v0.5 | `ارم` syntax |
| v0.7 | `?` operator syntax |

---

## SPEC-013 — Generics (العامة)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Generic function type parameters `<T>` |
| v0.6 | Generic struct type parameters |
| v0.6 | Monomorphization (basic) |

---

## SPEC-014 — Traits (السمات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.6 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.6 | Trait definition `سمة <name> { <fn_signatures> }` |
| v0.6 | Impl for struct `تنفيذ <trait> لـ <type>` |

---

## SPEC-015 — Patterns and Matching (المطابقة)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | v0.9 (Partial — if-let pattern pending) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Match expression `طابق <expr> { <pattern> => <expr>, ... }` |
| v0.5 | Wildcard `_` |
| v0.7 | If-let pattern `إذا طابق <expr> من <pattern>` |

---

## SPEC-016 — Comments (التعليقات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Line comment `//` |
| v0.1 | Block comment `/* */` |

---

## SPEC-017 — Literals (القيم الحرفية)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.1 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Integer literals |
| v0.1 | Float literals |
| v0.1 | Boolean literals `صحيح` / `خطأ` |
| v0.1 | String literals |
| v0.1 | Char literals |
| v0.1 | Null literal `فارغ` |

---

## SPEC-018 — Imports and Modules (الاستيراد والوحدات)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | v0.9 (Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Basic file import `استورد "module.sha"` |
| v0.7 | Stdlib prelude auto-import |

---

## SPEC-019 — Standard Library (المكتبة القياسية)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.9 (Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | `اطبع()` print function |
| v0.1 | `ادخل()` input function |
| v0.5 | Basic type aliases (`عدد`, `نص`, `منطقي`, `عائم`, `حرف`) |
| v0.7 | Stdlib loader — `src/stdlib_loader.rs` |

---

## SPEC-020 — FFI (الواجهة الخارجية)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.7 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.7 | `خارجي` keyword in lexer |

---

## SPEC-021 — Unsafe (الكتابة غير الآمنة)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.7 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.7 | `غير_آمن` and `مباشر` keywords in lexer |

---

## SPEC-022 — Async (البرمجة اللامتزامنة)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.7 |
| **Last Certified** | — (Not yet certified) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.7 | `تزامني` and `انتظر` keywords in lexer |

---

## SPEC-023 — Match Expression (التطابق)

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | v0.9 |
| **Stability** | `Stable` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Match expression, wildcard, enum patterns |
| v0.7 | Exhaustiveness checking (basic) |

---

## SPEC-024 — LLVM IR Backend

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.1 |
| **Last Certified** | v0.9 (Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.1 | Basic LLVM IR generation (alloca/store/load) |
| v0.5 | Function calls, struct GEP, loops |
| v0.7 | String globals, icmp, ret |
| v0.9 | Reference ptr types |

---

## SPEC-025 — Comprehensive Programs

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.5 |
| **Last Certified** | v0.9 (Partial) |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.5 | Multi-feature program generation suite |
| v0.7 | 20 comprehensive test programs |
| v0.9 | Closure capture programs added |

---

## SPEC-026 — Fuzz and Stress

| الحقل | القيمة |
|-------|--------|
| **Introduced** | v0.7 |
| **Last Certified** | v0.9 |
| **Stability** | `Experimental` |

### Changelog

| الإصدار | التغيير |
|---------|---------|
| v0.7 | Fuzz testing with 50 random programs |
| v0.9 | Stable fuzzer — no crashes |

---

## Appendix: Lifecycle Summary

| SPEC | Status | Stability | Introduced | Last Certified |
|------|--------|-----------|------------|----------------|
| SPEC-001 Variables | Certified | ⚠ Experimental | v0.1 | v0.1 (partial) |
| SPEC-002 Functions | Certified | ⚠ Experimental | v0.1 | v0.1 |
| SPEC-003 Control Flow | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-004 Operators | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-005 Loops | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-006 Structs | Certified | ⚠ Experimental | v0.1 | v0.1 (partial) |
| SPEC-007 Enums | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-008 Strings | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-009 Arrays | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-010 Ownership | Partial | ⚠ Experimental | v0.1 | v0.9 (partial) |
| SPEC-011 Closures | Partial | ⚠ Experimental | v0.5 | v0.9 (partial) |
| SPEC-012 Error Handling | Partial | ⚠ Experimental | v0.5 | — |
| SPEC-013 Generics | Partial | ⚠ Experimental | v0.5 | — |
| SPEC-014 Traits | Partial | ⚠ Experimental | v0.6 | — |
| SPEC-015 Patterns | Certified | ⚠ Experimental | v0.5 | v0.9 (partial) |
| SPEC-016 Comments | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-017 Literals | Certified | ✅ Stable | v0.1 | v0.1 |
| SPEC-018 Imports | Partial | ⚠ Experimental | v0.5 | v0.9 (partial) |
| SPEC-019 Std Library | Partial | ⚠ Experimental | v0.1 | v0.9 (partial) |
| SPEC-020 FFI | Planned | ⚠ Experimental | v0.7 | — |
| SPEC-021 Unsafe | Planned | ⚠ Experimental | v0.7 | — |
| SPEC-022 Async | Planned | ⚠ Experimental | v0.7 | — |
| SPEC-023 Match | Certified | ✅ Stable | v0.5 | v0.9 |
| SPEC-024 LLVM IR | Certified | ⚠ Experimental | v0.1 | v0.9 (partial) |
| SPEC-025 Comprehensive | Certified | ⚠ Experimental | v0.5 | v0.9 (partial) |
| SPEC-026 Fuzz | Certified | ⚠ Experimental | v0.7 | v0.9 |
