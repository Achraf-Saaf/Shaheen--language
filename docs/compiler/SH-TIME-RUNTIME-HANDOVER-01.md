# SH-TIME-RUNTIME-HANDOVER-01 — الشريحة الرابعة: نصف التنفيذ للساعة

**التاريخ:** 2026-11-03 · **العامل:** مساعد المالك · **الملف الملموس:** `src/qamar/runtime.c` فقط
**الشريحة السابقة:** `SH-FILES-RUNTIME-HANDOVER-01.md` (الملفات) · **المرجع:** `SH-RUNTIME-SURFACE-GAP-01.md`

## 1. المقياس قبل الكتابة

`src/stdlib/وقت.sha` يعلن 13 دالة. ثلاث منها تعمل اليوم بقياس مباشر
(`SH-STDLIB-REACHABILITY-01.md`: `وقت — 3 من 13`) وهي `وقت_الحالي` و`وقت_حالي_ملي`
و`وقت_نوم`، ولها تنفيذ في أعلى الملف. العشر الباقية لا صف خفض لها ولا رمز C:
تنسيق التاريخ، حقول الطاقم الست، وقياس الزمن.

## 2. ما كُتب في `src/qamar/runtime.c`

| اسم اللغة | الرمز C | التوقيع C | العقد |
|---|---|---|---|
| `وقت_نص(طاقم: عدد)` | `shahin_time_to_text` | `char*(int64_t)` | `yyyy-mm-dd hh:mm:ss` بالتوقيت المحلي، نص على الكومة |
| `وقت_نص_ISO(طاقم: عدد)` | `shahin_time_to_iso8601` | `char*(int64_t)` | `yyyy-mm-ddThh:mm:ss` — بفاصل `T` وبلا لاحقة منطقة (قرار §4) |
| `وقت_سنة(طاقم: عدد)` | `shahin_time_year` | `int64_t(int64_t)` | سنة كاملة (2025 لا 125) |
| `وقت_شهر(طاقم: عدد)` | `shahin_time_month` | `int64_t(int64_t)` | **1..12** لا 0..11 — `tm_mon` داخلي فقط |
| `وقت_يوم(طاقم: عدد)` | `shahin_time_day` | `int64_t(int64_t)` | 1..31 |
| `وقت_ساعة(طاقم: عدد)` | `shahin_time_hour` | `int64_t(int64_t)` | 0..23 |
| `وقت_دقيقة(طاقم: عدد)` | `shahin_time_minute` | `int64_t(int64_t)` | 0..59 |
| `وقت_ثانية(طاقم: عدد)` | `shahin_time_second` | `int64_t(int64_t)` | 0..60 (قبيسة) |
| `قياس_وقت_بداية()` | `shahin_time_mark_start` | `int64_t(void)` | نانو-ثانية أحادية الاتجاه (QueryPerformanceCounter / CLOCK_MONOTONIC) |
| `قياس_وقت_نهاية()` | `shahin_time_mark_end` | `int64_t(void)` | مثلها؛ الفرق حساب المستدعي |
| — (لا اسم له في الديباجة) | `shahin_time_elapsed_ms` | `int64_t(int64_t, int64_t)` | فرق بمللي؛ يعيد 0 للترتيب المقلوب أو السالب |

`طاقم` = ثوانٍ منذ الحقبة، وهي وحدة `shahin_get_time` الموجودة — فلا تحويل بين
الدوال. طاقم لا يمكن تفكيكه يعيد نصاً `NULL` والحقول صفراً، لا انهياراً.

## 3. وصفة الدمج لفريق الملكية

**(أ) صفوف الخفض** — `src/ast_to_mir.rs` (الجدول قرب السطر 10544) ومقابله في `src/arena_to_mir.rs`:

```rust
"وقت_نص"          => Some("shahin_time_to_text"),
"وقت_نص_ISO"      => Some("shahin_time_to_iso8601"),
"وقت_سنة"         => Some("shahin_time_year"),
"وقت_شهر"         => Some("shahin_time_month"),
"وقت_يوم"         => Some("shahin_time_day"),
"وقت_ساعة"        => Some("shahin_time_hour"),
"وقت_دقيقة"       => Some("shahin_time_minute"),
"وقت_ثانية"       => Some("shahin_time_second"),
"قياس_وقت_بداية"  => Some("shahin_time_mark_start"),
"قياس_وقت_نهاية"  => Some("shahin_time_mark_end"),
```

**(ب) صفوف السجل** في `builtin_registry::builtin_ownership_signatures` — كلها `Copy`
(وسيط واحد `عدد` أو لا وسيط):

```rust
("وقت_نص", vec![ParamOwnership::Copy]),
("وقت_نص_ISO", vec![ParamOwnership::Copy]),
("وقت_سنة", vec![ParamOwnership::Copy]),
("وقت_شهر", vec![ParamOwnership::Copy]),
("وقت_يوم", vec![ParamOwnership::Copy]),
("وقت_ساعة", vec![ParamOwnership::Copy]),
("وقت_دقيقة", vec![ParamOwnership::Copy]),
("وقت_ثانية", vec![ParamOwnership::Copy]),
("قياس_وقت_بداية", vec![]),
("قياس_وقت_نهاية", vec![]),
```

بدون (ب) يقف البناء عند E30010 قبل أن يُقرأ الخفض أصلاً — الشاهد مقياس في
`SH-FILES-RUNTIME-HANDOVER-01.md` §3(ج) وفي جدول الوصول `SH-STDLIB-REACHABILITY-01.md`.

**(ج) تصاريح LLVM** (`src/mir_to_ir.rs`، ناحيتي) تُزاد مع الخفض في نفس التغيير:

```rust
"declare i8* @shahin_time_to_text(i64)"
"declare i8* @shahin_time_to_iso8601(i64)"
"declare i64 @shahin_time_year(i64)"
"declare i64 @shahin_time_month(i64)"
"declare i64 @shahin_time_day(i64)"
"declare i64 @shahin_time_hour(i64)"
"declare i64 @shahin_time_minute(i64)"
"declare i64 @shahin_time_second(i64)"
"declare i64 @shahin_time_mark_start()"
"declare i64 @shahin_time_mark_end()"
```

## 4. قرار مطلوب من المالك

1. **لاحقة المنطقة الزمنية:** `وقت_نص_ISO` بلا وسيط منطقة، فكتبت التوقيت المحلي
   بدون `Z` ولا `+03:00`. إضافة لاحقة غالية خطأ أسوأ من غيابها. لو أُريد UTC أو
   إزاحة فالإعلان يحتاج وسيطاً — قرار مواصفة لا تنفيذ.
2. **`قياس_وقت_بداية/نهاية`:** نفّذت الاثنتين كقراءة لنفس الساعة الأحادية؛ الفرق
   على المستدعي. القراءة الأخرى («النهاية تُرجع الزمن منذ آخر بداية») تتطلب حالة
   عامة تخفيها، فيزداد تداخل قياسين في برنامج واحد. أُبقيت الحالة بلا سر.
3. **وحدة القياس:** نانو-ثانية. لو أُردت مللي-ثانية فسطر واحد في كل من الدالتين.

## 5. القياس

`.temp/gap63/timecheck.c` يربط `src/qamar/runtime.c` ببروتوكول C مستقل (لا المترجم
ولا `cargo`): 19 فحصاً — تنسيق معروف الطاقم، اتفاق النص مع قراء الحقول، الشهر من
واحد، الطاقم المستحيل لا ينهار، الساعة الأحادية تتقدّم، وقياس 30 مللي يقرأ 30.

**النتيجة: 19/19 ناجحة، خروج 0، وبناء بلا تحذير في الكود الجديد.**

```bash
cd /a/wtd/wtd && export PATH="/a/wtd/wtd/w64devkit/bin:$PATH" \
  TEMP="A:/wtd/.shahin_tmp" TMP="A:/wtd/.shahin_tmp"
mkdir -p .temp/gap63/tc2 && cd .temp/gap63/tc2
gcc -std=gnu99 -Wall -Wextra -Wno-unused-parameter -o tc.exe ../timecheck.c \
  /a/wtd/wtd/src/qamar/runtime.c -lm && ./tc.exe
```
