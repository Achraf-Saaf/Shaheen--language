# SH-ARRAY-RUNTIME-HANDOVER-01 — الشريحة السادسة: نصف التنفيذ للمصفوفة وقوائم القاموس

**التاريخ:** 2026-11-03 · **العامل:** مساعد المالك · **الملف الملموس:** `src/qamar/runtime.c` فقط
**الشريحة السابقة:** `SH-TEXT-RUNTIME-HANDOVER-01.md` (النصوص والمؤشرات) · **المرجع:** `SH-STDLIB-REACHABILITY-01.md`

## 1. المقياس قبل الكتابة

`src/stdlib/مصفوفة.sha` يعلن 12 دالة، و`قاموس.sha` يعلن 9. بالمسح الساكن ثم بقول
المترجم (`SH-STDLIB-REACHABILITY-01.md`):

| المكتبة | معلَن | تعمل اليوم | بلا صف خفض ولا رمز C |
|---|---|---|---|
| `مصفوفة` | 12 | 2 (و2 تتعثر بوسيط حقيقي) | **7** |
| `قاموس` | 9 | 0 | **4** — منها 3 نصّها موجود أصلاً (`shahin_dict_add/_get/_contains/_delete/_count/_free`) |

فالمطلوب من ناحيتي تسعة رموز فقط: أفعال المصفوفة السبعة، وقائمتا القاموس
(مفاتيح/قيم). الثلاثة الباقية من `قاموس_أدرج/احصل/موجود/احذف/عدد` نقصها خفضٌ
وسطرُ سجل لا كومة.

**قالب الخانات الذي التزمت به:** الخمس الموجودة (`جديدة/احصل/عين/طول/حرر`) تعمل
على `element_size == sizeof(void*)` وتخزّن قيمة `عدد` **في الخانة نفسها**
(`shahin_array_get` يقرأ `*(void**)slot` ويرفض أي حجم آخر). فالفرز والبحث والإدراج
تعامِل الخانات كـ`int64` لا كعناوين، وترفض غير هذا القالب بتشخيص واحد بدل
تفسير خاطئ للبيانات.

## 2. ما كُتب في `src/qamar/runtime.c`

| اسم اللغة | الرمز C | التوقيع C | العقد |
|---|---|---|---|
| `مصفوفة_كبر(م، طول_جديد)` | `shahin_array_grow` | `void(void*,int64_t)` | توسيع فقط: طلب أقل من الطول الحالي **لا يُنقِص ولا يُتلف عنصراً**، والزيادة تخانات جديدة مصفّرة (قرار §5.1) |
| `مصفوفة_أزل(م، مؤشر)` | `shahin_array_remove_at` | `void(void*,int64_t)` | نقل الذيل يساراً و`طول--`؛ خارج الحدود → تشخيص بلا تغيير. **لا يحرّر العنصر**: ملكية النوع لا تُستنتج من الخام (`shahin_array_drop_elements` يقول ذلك حرفياً) |
| `مصفوفة_أدرج(م، مؤشر، قيمة: عدد)` | `shahin_array_insert_at` | `int64_t(void*,int64_t,int64_t)` | 1 نجاح/0 رفض؛ `مؤشر == الطول` إضافة، وما بعدها مرفوض لا صامت؛ ينمو بالمضاعفة عند الامتلاء فقط |
| `مصفوفة_عكس(م)` | `shahin_array_reverse` | `void(void*)` | انعكاس في الموضع |
| `مصفوفة_دور(م)` | `shahin_array_rotate_left` | `void(void*)` | تدوير **بخطوة واحدة** (الأول إلى الآخر) — لا وسيط مسافة في الإعلان (قرار §5.2) |
| `مصفوفة_رتب(م، تنازلي: عدد)` | `shahin_array_sort` | `void(void*,int64_t)` | `qsort` على القيم كـ`int64`؛ `تنازلي != 0` عكسي. غير مستقرّ ولا معاد-الدخل (خالة ملف واحدة؛ لا حاجة لها في مترابط واحد) |
| `مصفوفة_ابحث(م، قيمة: عدد)` | `shahin_array_index_of` | `int64_t(void*,int64_t)` | أول خانة تساوي القيمة وإلا −1؛ null أو قالب آخر → −1 لا انهيار |
| `قاموس_مفاتيح(ق)` | `shahin_dict_keys` | `void*(void*)` | `ShahinArray*` بخانات `char*` **مستعارة** من العقد (لا يملكها الناتج، ولا يحرّرها) |
| `قاموس_قيم(ق)` | `shahin_dict_values` | `void*(void*)` | مثلها بالقيم، وبالترتيب نفسه |

ينمو `مصفوفة_كبر` لأي حجم عنصر موجب صالح في واصف المصفوفة، لا لقالب الخانات
ذات الثمانية بايت فقط؛ اختبار C يثبت حفظ خانة `int32` وتصفير الخانات الجديدة.

الترتيب الخارج من `قاموس_مفاتيح` **عكس ترتيب الإضافة**، لأن `shahin_dict_add`
يُدخل في رأس القائمة المروحية. وعدُ «ترتيب الإضافة» يحتاج ذيلَ مؤشر في بنية
القاموس، وهو قرار §5.4 لا تفصيل تنفيذ.

## 3. عيب كشفه البروب قبل أن يخرج من هنا

أول كتابة لـ`مصفوفة_أدرج` كانت تنمو بلا شرط: `reserve(capacity*2)` تُستدعى عند
كل إدراج، فبعد ~35 إدراجاً يطلب الحجم عشرات الجيجابايت، ويفشل `malloc`، ثم
تنقلب السعة على نفسها سالبة فيصير الشرط `min <= capacity` صحيحاً وتُكتب
الإدراجات خارج المخزن — أي **تلف كومة صامت**. البروب (400 إدراج متكرر عند الرأس)
أظهر الرأس `25` والذيل `0` بدل `399` و`5`، مع 374 تشخيص «تعذّر التحجز».
التصحيح: النمو عند امتلاء المخزن فقط، ورفض صريح لو أضرت المضاعفة (`want <=
capacity`). البروب بعد ذلك **71/71**.

## 4. وصفة الدمج لفريق الملكية

**(أ) صفوف الخفض** — `src/ast_to_mir.rs` (الجدول قرب 10568، حيث صفوف المصفوفة
الموجودة) ومقابلها في `src/arena_to_mir.rs`:

```rust
"مصفوفة_كبر"    | "مصفوفه_كبر" => Some("shahin_array_grow"),
"مصفوفة_أزل"    | "مصفوفه_ازل" => Some("shahin_array_remove_at"),
"مصفوفة_أدرج"   | "مصفوفه_ادرج" => Some("shahin_array_insert_at"),
"مصفوفة_دور"    => Some("shahin_array_rotate_left"),
"مصفوفة_عكس"    | "مصفوفه_عكس" => Some("shahin_array_reverse"),
"مصفوفة_رتب"    | "مصفوفه_رتب" => Some("shahin_array_sort"),
"مصفوفة_ابحث"   | "مصفوفه_ابحث" => Some("shahin_array_index_of"),
"قاموس_مفاتيح"  | "قاموس_مفاتيح" => Some("shahin_dict_keys"),
"قاموس_قيم"     => Some("shahin_dict_values"),
```

**(ب) صفوف السجل** — وسائط المصفوفة المتغيرة `MutBorrow`، والفهارس والقيم `Copy`؛ لا وسيط يُنقل:

```rust
("مصفوفة_كبر", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
("مصفوفة_أزل", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
("مصفوفة_أدرج", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy, ParamOwnership::Copy]),
("مصفوفة_دور", vec![ParamOwnership::MutBorrow]),
("مصفوفة_عكس", vec![ParamOwnership::MutBorrow]),
("مصفوفة_رتب", vec![ParamOwnership::MutBorrow, ParamOwnership::Copy]),
("مصفوفة_ابحث", vec![ParamOwnership::Borrow, ParamOwnership::Copy]),
("قاموس_مفاتيح", vec![ParamOwnership::Copy]),
("قاموس_قيم", vec![ParamOwnership::Copy]),
```

**(ج) تصاريح LLVM** (`src/mir_to_ir.rs`، ناحيتي):

```
"declare void @shahin_array_grow(i8*, i64)"
"declare void @shahin_array_remove_at(i8*, i64)"
"declare i64 @shahin_array_insert_at(i8*, i64, i64)"
"declare void @shahin_array_rotate_left(i8*)"
"declare void @shahin_array_reverse(i8*)"
"declare void @shahin_array_sort(i8*, i64)"
"declare i64 @shahin_array_index_of(i8*, i64)"
"declare i8* @shahin_dict_keys(i8*)"
"declare i8* @shahin_dict_values(i8*)"
```

**(د) ما بقي ناقصاً في `قاموس` بعد هذه الشريحة:** `قاموس_أدرج/احصل/موجود/احذف/عدد`
لها نص C كامل (`shahin_dict_add/_get/_contains/_delete/_count`) فلا ينقصها إلا
(أ) و(ب) — وهي القائمة الرخيصة في جدول الوصول. و`قاموس_حرر` + `نص_حرر` +
`مصفوفة_حرر` **ليست رخيصة**: تقييدها قرار أمان لا سهو (`§5.5`).

**قيد اختباري يمسّ ثلاثة أسماء:**
`tests/stdlib_authority_axis.rs::declarations_without_a_runtime_stay_unregistered`
كان القيد يثبت غياب الخفض لـ`مصفوفة_كبر` و`مصفوفة_أزل` و`مصفوفة_أدرج`؛ نُقلت
حالة الرفض إلى `تخصير_عنوان`، الذي ما زال إعلاناً بلا تنفيذ. الأسماء المدعومة
تُختبر الآن كـbuiltins ذات خفض وABI.

## 5. قرارات مطلوبة من المالك

1. **`مصفوفة_كبر` والتصغير:** اخترت ألا تنقص أبداً؛ «توسيع» لا تعني إلقاء عناصر،
   والتصغير يحتاج قراراً ماذا يحدث لما تجاوز الحدّ الجديد.
2. **`مصفوفة_دور`:** خطوة واحدة. لو أُريدت مسافة متغيّرة فالإعلان يحتاج وسيطاً —
   قرار مواصفة لا تنفيذ.
3. **`مصفوفة_رتب` لأنواع غير `عدد`:** القالب الحالي ثماني الخانات بقيم مضمّنة؛
   مصفوفة نصوص أو تجميعة تحتاج دالة مقارنة تُمرَّر من المترجم (المولّد يعرف
   النوع، الـABI هنا لا يعرفه). لم أخترع مقارنة للمؤشرات بالترجمة المعجمية لأن
   مصفوفة النصوص إعلانها `م: مصفوفة` لا `مصفوفة نص`.
4. **ترتيب `قاموس_مفاتيح`:** عكس الإضافة اليوم. «ترتيب الإضافة» وعدٌ يحتاج ذيل
   قائمة في `shahin_dict_t`؛ «بلا ترتيب» يحتاج توثيقاً. لا شيء منهما قرار مساعد.
5. **من يملك خانات `قاموس_مفاتيح`/`قاموس_قيم`؟** جعلتها مستعارة (لا تُحرَّر) لأن
   القاموس يبقى حيّاً بعد القائمة. لو أُريد ناتجاً مستقلاً فالتحرير يحتاج نسخ
   المفاتيح، وهو تغيير في العقد لا في السطر.

## 6. كيف أُثبت هذا الشريحة

```sh
cd .temp/gap63/ac6 && gcc -O0 -w -o ac.exe ../arraycheck.c ../../src/qamar/runtime.c && ./ac.exe
#   arraycheck: 71/71  (400 إدراج، فرز بعتبات، خارج الحدود، فارغة، قالب خطأ)
gcc -O0 -w -o tc.exe ../textcheck.c   ../../src/qamar/runtime.c && ./tc.exe   # 71/71
gcc -O0 -w -o fc.exe ../filecheck.c   ../../src/qamar/runtime.c && ./fc.exe   # 41/41
gcc -O0 -w -o wc.exe ../timecheck.c   ../../src/qamar/runtime.c && ./wc.exe   # 19/19
gcc -O2 -Wall -c -o /dev/null ../../src/qamar/runtime.c                        # بلا إنذار جديد
```

كل بروتوكولات الشرائح 3–6 خضراء بعد هذا التغيير، فالتسليم تراكمي لا مستبدل.

## 7. Implementation status update — array growth

The compiler now registers `مصفوفة_كبر` as a two-argument mutating builtin,
lowers it to `shahin_array_grow`, declares the runtime ABI, and records a
`Structural` fact in both Legacy and Arena MIR. The first parameter is a
`MutBorrow`; a live element borrow is rejected rather than silently invalidated.

The public parameter is named `طول_جديد`: the runtime treats the request as a
new logical length, not reserved capacity. Runtime growth preserves existing
bytes, zeroes newly exposed elements for any valid positive element size,
rejects negative lengths, and never shrinks. Tests cover typed 4-byte elements
at the C runtime boundary and end-to-end numeric arrays on both compiler paths.

Numeric `مصفوفة_أدرج` and `مصفوفة_أزل` are also lowered with matched
`Structural` facts on both routes. B24 verifies runtime insertion, removal,
append-at-length, out-of-bounds preservation, and rejection of unsupported
element types; the array evidence census verifies both facts are matched.

`مصفوفة_عكس`, `مصفوفة_دور`, and numeric `مصفوفة_رتب` now produce matched
`Structural` facts on Legacy and Arena. B24 exercises their runtime order on
both routes; numeric `مصفوفة_ابحث` returns an index or `-1` on both routes and
rejects non-numeric arrays. The census checks the structural facts without
changing the gate verdict.
