# SH-TEXT-RUNTIME-HANDOVER-01 — الشريحة الخامسة: نصف التنفيذ للنصوص والمؤشرات

**التاريخ:** 2026-11-03 · **العامل:** مساعد المالك · **الملف الملموس:** `src/qamar/runtime.c` فقط
**الشريحة السابقة:** `SH-TIME-RUNTIME-HANDOVER-01.md` (الساعة) · **المرجع:** `SH-STDLIB-REACHABILITY-01.md`

## 1. المقياس قبل الكتابة

`src/stdlib/نصوص.sha` يعلن 31 دالة، و`نظام.sha` يعلن 6 دوال مؤشر. بالمسح الساكن
(`.temp/gap63/surface.py`) ثم بقياس المترجم نفسه (`SH-STDLIB-REACHABILITY-01.md`):

| المكتبة | معلَن | يعمل اليوم | بلا صف خفض ولا رمز C |
|---|---|---|---|
| `نصوص` | 31 | 14 | **16** |
| `نظام` | 6 (منها 3 طباعة) | 3 | **5** (+`لا_شيء` محجوب بـ E30010) |

الحاجز الذي يمنع وصولها إلى الخلف هو `builtin_registry` (E20024) لا هذا الملف؛
فما كُتب هنا هو **نصف التنفيذ** الذي يصبح الدمج بعده وصفَين آليّين.

## 2. ما كُتب في `src/qamar/runtime.c`

عقدABI المتّبع: `نص`/`مؤشر` = `i8*`، `عدد` = `i64`، `عشري` = `double`، و`منطقي`
يُعاد `i64` بقيمة 0/1 — نفس شكل `shahin_str_compare` و`shahin_string_empty`
الموجودتين. وكل موضع في هذه المكتبة **رقم نقطة ترميز (codepoint)** لا رقم بايت،
وهو ما تعمله أصلاً `طول_نص` و`حرف_في_موضع` و`نص_فرعي`.

| اسم اللغة | الرمز C | التوقيع C | العقد |
|---|---|---|---|
| `نص_يبدأ_ب(ن، ب)` | `shahin_str_starts_with` | `int64_t(void*,void*)` | 1/0؛ الوسيط الفارغ (أو NULL) مطابقة دائمة |
| `نص_ينتهي_ب(ن، ب)` | `shahin_str_ends_with` | `int64_t(void*,void*)` | 1/0؛ اللاحقة أطول من النص = 0 |
| `نص_ابحث_من(ن، نمط، من)` | `shahin_str_find_from` | `int64_t(void*,void*,int64_t)` | أول موضع `>= من` بنقاط الترميز، أو −1؛ `من` السالب يُصفَّر، و`النمط` الفارغ يطابق عند `من` داخل الحدّين |
| `استبدال_كل(ن، من، إلى)` | `shahin_str_replace_all` | `char*(void*,void*,void*)` | غلاف على `shahin_string_replace` — يستبدل كل المطابقات فعلاً؛ رمز مستقل ليبقى الإعلانان مستقلّين |
| `نص_كرر(ن، عدد)` | `shahin_str_repeat` | `char*(void*,int64_t)` | `عدد <= 0` يعيد نصاً فارغاً؛ تجاوز حجم الكومة يعيد NULL بدل الكتابة خارج الحدّ |
| `نص_تقسيم(ن، فاصل)` | `shahin_str_split` | `void*(void*,void*)` | `ShahinArray*` بعناصر `char*` (`element_size == sizeof(void*)`)؛ «a,,b» → 3 قطع إحداها فارغة؛ فاصل NULL/فارغ = قطعة واحدة؛ النص الفارغ = قطعة فارغة واحدة |
| `نص_فاصل_إلى_أرقام(ن، فاصل)` | `shahin_str_split_numbers` | `void*(void*,void*)` | التقسيم نفسه ثم `atoll` لكل قطعة مخزَّنة في القالب كما يقرؤها `مؤشر_إلى_عدد`؛ قطعة غير رقمية → 0 (كـ`نص_إلى_عدد`) |
| `عشري_إلى_نص(قيمة)` | `shahin_double_to_text` | `char*(double)` | `%.15g`: «0.1+0.2» → `"0.3"`، و`1/3` → `"0.333333333333333"` (قرار §5.3) |
| `نص_أكبر(ن)` | `shahin_str_upper` | `char*(void*)` | تكبير ASCII؛ البايتات غير العربية واللاتينية غير الموسّدة تمرّ كما هي فلا تنكسر سلسلة UTF-8 |
| `نص_أصغر(ن)` | `shahin_str_lower` | `char*(void*)` | مثلها بالعكس |
| `نص_عكس_حالة(ن)` | `shahin_str_swap_case` | `char*(void*)` | قلب حالة الحرف اللاتيني فقط |
| `نص_قص_بادئ(ن)` | `shahin_str_trim_left` | `char*(void*)` | مسح البياض من البداية (مسافة/تاب/سطر جديد/CR/VT/FF) |
| `نص_قص_نهاية(ن)` | `shahin_str_trim_right` | `char*(void*)` | مسح البياض من النهاية |
| `نص_قص(ن)` | `shahin_str_trim` | `char*(void*)` | الطرفان |
| `مؤشر_من(قيمة)` | `shahin_ptr_from_number` | `void*(int64_t)` | تحويل عدد إلى عنوان |
| `مؤشر_إلى_عدد(م)` | `shahin_ptr_to_number` | `int64_t(void*)` | عكس السابقة |
| `لا_شيء()` | `shahin_null_pointer` | `void*(void)` | العنوان المعدوم. الإيقاف هنا front-end لا runtime: `لا_شيء` مسجَّل منشئاً لـ`اختياري` فيصطدم (مرجع §4 في جدول الوصول) |
| `مؤشر_احصل(م)` | `shahin_ptr_read` | `int64_t(void*)` | قراءة `int64` من العنوان؛ NULL → 0 بدل انهيار |
| `مؤشر_عين(م، قيمة)` | `shahin_ptr_write` | `void(void*,int64_t)` | كتابة؛ NULL لا فعل |

**اثنان تُركا عمداً بلا تنفيذ** (§5). لا تخمين في مواصفة: `نص_يوافق` لا يُعرف هل
«نمط» عنده glob أم regex، و`تخصير_عنوان(م: مؤشر) -> مؤشر` لا حجم له ولا نوع.

## 3. عيبان موجودان أصلاً — مصحَّحان، بالقياس قبل وبعد

هذان الاسمان **مسجَّلان وخافضان اليوم**، فالعيبان يريان المستخدم الآن لا بعد الدمج.
الشاهد: نفس ملف C صغير (`.temp/gap63/witness.c`) مبنيّ مرّتين — على `runtime.c`
من نسخة الـcommit (`git show HEAD:wtd/src/qamar/runtime.c`) وعلى الشجرة العاملة.

**(أ) `نص_ابحث` يعيد موضعاً بالبايت والمكتبة تعدّ بنقاط الترميز.**

```
قبل:  نص_ابحث("السلام عليكم","عليكم") = 13   طول_نص = 12
      نص_فرعي(ن، الموضع، الطول) = ""            ← القصّ وقع خارج النص
بعد:  نص_ابحث("السلام عليكم","عليكم") = 7    طول_نص = 12
      نص_فرعي(ن، الموضع، الطول) = "عليكم"
```

لأن `من = 13 > الطول = 12` كان `نص_فرعي` يعيد فارغاً بصمت: العبارة المتعارفة
`نص_فرعي(ن، نص_ابحث(ن، ب)، طول_نص(ن))` لا تعمل على أي نص عربي. ASCII لا يتغيّر
(البايت = نقطة ترميز)، ولا مستخدم في الشجرة يقرأ القيمة العددية: المستندات في
`tests/*.rs` تتحقّق من الصحّة/الخطأ فقط (`tests/stdlib_authority_axis.rs:201`
يرجع `موضع` دون الجزم بقيمته)، و`src/stdlib/محلل_نحوي.sha:526` يكتفي بـ`>= 0`.

**(ب) `استبدال_نص` لم يكن ينهي ناتجه حين ينتهي المصدر بالمطابقة.**

حلقة الاستبدال تخرج بـ`while (*p)` حين تكون آخر مطابقة الملاصقة للنهاية، فلا
تكتب `'\0'` أبداً:

```
قبل:  استبدال_نص("ددد","د","خالد") -> "خالدخالدخالدA"  strlen=25 (الصحيح 24)
بعد:  استبدال_نص("ددد","د","خالد") -> "خالدخالدخالد"    strlen=24
```

قراءة تتجاوز ما استُخصَص بالكومة، وطولها يعتمد على ما يلي الكتلة في الذاكرة.
التصحيح سطران: `*dest = '\0'` بعد الحلقة، و`dest += strlen(p)` قبل الـ`break`
(بدون الثاني كان الذيل يُبتر — وهذا تحديداً ما كشفه البروب بعد التصحيح الأول،
حيث فشل «استبدال بفاصل عربي» و«حذف بالمسح» قبل أن يُصحَّح).

**لا انحدار مقياس:** من 648 برنامجاً في `tests/e2e/corpus.txt`، 15 تستدعي دالة
نصّ تغيّر نصفها. نتائجها في `.temp/gap63/corp_stage.txt`: لا فشل واحد عند الربط
ولا عند تجميع `runtime.c` — الجميع إما `[PARSE]` أو E20004 (استيراد نسبي كسرته
عزلتي) أو E30010، وهي عائلات حمراء قبل هذه الشريحة. اثنان يبنيان ويعملان بخروج 0
(`compiler/span.sha`، `examples/e01b_string_concat.sha`).

## 4. وصفة الدمج لفريق الملكية

**(أ) صفوف الخفض** — `src/ast_to_mir.rs` (الجدول قرب 10548) ومقابلها في
`src/arena_to_mir.rs`. الأسماء مسجّلة بكل تهجئات الهمز لأن المطابقة ساكنة:

```rust
"نص_يبدأ_ب" | "نص_يبدا_ب"        => Some("shahin_str_starts_with"),
"نص_ينتهي_ب" | "نص_ينتهى_ب"      => Some("shahin_str_ends_with"),
"نص_ابحث_من"                     => Some("shahin_str_find_from"),
"استبدال_كل"                     => Some("shahin_str_replace_all"),
"نص_كرر"                         => Some("shahin_str_repeat"),
"نص_تقسيم"                       => Some("shahin_str_split"),
"نص_فاصل_إلى_أرقام" | "نص_فاصل_الى_ارقام" => Some("shahin_str_split_numbers"),
"عشري_إلى_نص" | "عشري_الى_نص"    => Some("shahin_double_to_text"),
"نص_أكبر" | "نص_اكبر"            => Some("shahin_str_upper"),
"نص_أصغر" | "نص_اصغر"            => Some("shahin_str_lower"),
"نص_عكس_حالة"                    => Some("shahin_str_swap_case"),
"نص_قص_بادئ" | "نص_قص_بادي"      => Some("shahin_str_trim_left"),
"نص_قص_نهاية"                    => Some("shahin_str_trim_right"),
"نص_قص"                          => Some("shahin_str_trim"),
"مؤشر_من"                        => Some("shahin_ptr_from_number"),
"مؤشر_إلى_عدد" | "مؤشر_الى_عدد" => Some("shahin_ptr_to_number"),
"لا_شيء"                         => Some("shahin_null_pointer"),
"مؤشر_احصل"                      => Some("shahin_ptr_read"),
"مؤشر_عين"                       => Some("shahin_ptr_write"),
```

**(ب) صفوف السجل** في `builtin_registry::builtin_ownership_signatures` — كلها
`Copy` (لا وسيط يُنقل؛ الدوال تقرأ ولا تتلفّق):

```rust
("نص_يبدأ_ب", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
("نص_ينتهي_ب", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
("نص_ابحث_من", vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy]),
("استبدال_كل", vec![ParamOwnership::Copy, ParamOwnership::Copy, ParamOwnership::Copy]),
("نص_كرر", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
("نص_تقسيم", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
("نص_فاصل_إلى_أرقام", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
("عشري_إلى_نص", vec![ParamOwnership::Copy]),
("نص_أكبر", vec![ParamOwnership::Copy]),
("نص_أصغر", vec![ParamOwnership::Copy]),
("نص_عكس_حالة", vec![ParamOwnership::Copy]),
("نص_قص_بادئ", vec![ParamOwnership::Copy]),
("نص_قص_نهاية", vec![ParamOwnership::Copy]),
("نص_قص", vec![ParamOwnership::Copy]),
("مؤشر_من", vec![ParamOwnership::Copy]),
("مؤشر_إلى_عدد", vec![ParamOwnership::Copy]),
("لا_شيء", vec![]),
("مؤشر_احصل", vec![ParamOwnership::Copy]),
("مؤشر_عين", vec![ParamOwnership::Copy, ParamOwnership::Copy]),
```

**(ج) تصاريح LLVM** (`src/mir_to_ir.rs`، ناحيتي) تُزاد مع الخفض في نفس التغيير:

```
"declare i64 @shahin_str_starts_with(i8*, i8*)"
"declare i64 @shahin_str_ends_with(i8*, i8*)"
"declare i64 @shahin_str_find_from(i8*, i8*, i64)"
"declare i8* @shahin_str_replace_all(i8*, i8*, i8*)"
"declare i8* @shahin_str_repeat(i8*, i64)"
"declare i8* @shahin_str_split(i8*, i8*)"
"declare i8* @shahin_str_split_numbers(i8*, i8*)"
"declare i8* @shahin_double_to_text(double)"
"declare i8* @shahin_str_upper(i8*)"
"declare i8* @shahin_str_lower(i8*)"
"declare i8* @shahin_str_swap_case(i8*)"
"declare i8* @shahin_str_trim_left(i8*)"
"declare i8* @shahin_str_trim_right(i8*)"
"declare i8* @shahin_str_trim(i8*)"
"declare i8* @shahin_ptr_from_number(i64)"
"declare i64 @shahin_ptr_to_number(i8*)"
"declare i8* @shahin_null_pointer()"
"declare i64 @shahin_ptr_read(i8*)"
"declare void @shahin_ptr_write(i8*, i64)"
```

**تحذير عن صفتين مُقيَّدتَين بصفوف اختبار:**
`tests/stdlib_authority_axis.rs::declarations_without_a_runtime_stay_unregistered`
يجزم أن `نص_كرر` و`نص_تقسيم` (مع `مصفوفة_كبر/أزل/أدرج`) غير مخفَضتين وغير مسجّلتين
*لأنه لا تنفيذ لهما*. فرضيّة هذا القيد زالت عن الاسمين الآن — نصف التنفيذ C موجود،
فإمّا أن يُحدَّث المقيّد إلى «لا تُسجَّل إلا إذا كان لها تنفيذ» (وهو ما يخدم
الغرض الأصلي)، أو يُترك الاسمان محجوبين. لم أمسّ الملف: الصف اختباري لفريق
الملكية. كذلك `release_entry_points_remain_fail_closed` يُبقي `نص_حرر` و
`مصفوفة_حرر` محجوبين **عمداً** لا سهواً — فلا يُدرجان في قائمة «المكاسب الرخيصة».

## 5. قرارات مطلوبة من المالك

1. **`نص_يوافق(ن، نمط)`:** لم أنفّذها. «اختبار الأنماط» في رأس القسم يحتمل glob
   (`*` و`?`) ويحتمل regex، والفرق مواصفة لا تفصيل تنفيذ. أقلّ من سطر واحد في
   كل تفسير، والتفسير الخطأ يلتزم به المترجم.
2. **`تخصير_عنوان(م: مؤشر) -> مؤشر`:** الإعلان لا يقول كم يخصّص ولا لأي نوع،
   فلا معنى آمن وحيد. إن كان القصد «خصّص خانة عدد» فالإعلان يحتاج وسيطاً.
3. **صيغة `عشري_إلى_نص`:** `%.15g`، فتُطبع `0.3` و`3` (بلا `.0`). البديلان:
   `%.17g` (دقة كاملة لكن `0.10000000000000001`) أو إلزام رقم عشري ظاهر.
4. **هل يُقبل أن تكون `من` في `نص_ابحث_من` بنقاط الترميز** بينما `شاهين_طول`
   ونحوه كذلك — نعم، وهذا ما نفّذته؛ لكن `نص_ابحث` القديمة كانت بالبايت،
   وتصحيحها (أ) غيّر سلوكها على النصوص غير اللاتينية. لو أراد المالك موضعاً
   بالبايت لأسباب FFI فالأصحّ إعلان صرافَين لا رقم واحد ذا معنيين.
5. **تمثيل ناتج `نص_تقسيم`:** أعدت `ShahinArray*` بعناصر `char*`، لأن مسالك
   `مؤشر_احصل`/الفهرسة تقرأ هذا القالب. التمثيل البديل (مقطع واحد + جدول إزاحات)
   أقل استهلاكاً لكنه يحتاج دوال وصول جديدة.

## 6. كيف أُثبت هذا الشريحة (بلا قفل على `shahin.exe`)

`runtime.c` يُجمَّع من القرص عند كل ربط، فالإثبات لا يحتاج `cargo build`:

```sh
# 1) بروتوكول المكتبة — 71 فحصاً على نصّ العربية والمؤشرات
cd .temp/gap63/tc5 && gcc -O0 -w -o tc.exe ../textcheck.c ../../src/qamar/runtime.c && ./tc.exe
# 2) شاهد قبل/بعد على commit الأساس
git show HEAD:wtd/src/qamar/runtime.c > ../wit/runtime_old.c
gcc -O0 -w -o w.exe ../witness.c ../wit/runtime_old.c   # ثم على الشجرة العاملة
# 3) المربط الذي لا ينكسر: شرائح الملفات والساعة ما زالت خضراء
gcc -O0 -w -o x.exe ../filecheck.c ../../src/qamar/runtime.c && ./x.exe
gcc -O0 -w -o x.exe ../timecheck.c ../../src/qamar/runtime.c && ./x.exe
# 4) مسار اللغة الحقيقي (دالتان مسجَّلتان فقط حتى يُدمج §4)
echo 'دالة رئيسية() -> عدد { ... }' > p.sha && ../../target/debug/shahin.exe p.sha
```

`textcheck` صار **71/71**. ثلاث حالات مني كانت خاطئة في البروب نفسه لا في
التنفيذ (طول «السلام عليكم» 12 لا 13؛ «لا» فرعٌ من النص فلا تكون «غير موجودة»؛
وحالة `Émile`) — صُحِّحت في البروب، ولمُلِن أي توقّع يلائم تنفيذاً.
