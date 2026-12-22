# RESULTS — P2/S2: النصوص (UTF-8، تنسيق، مطابقة glob)

**التاريخ:** 2026-12-22 · **الشريحة:** P2 / S2 · **الحالة:** مغلقة قياسًا في debug؛ release قيد القياس النهائي
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

التنفيذ موجود في `src/qamar/runtime.c` والربط في `src/ast_to_mir.rs`، `src/mir_to_ir.rs`،
`src/builtin_registry.rs` و`src/stdlib/نصوص.sha`. الضوابط تقيس السلوك التالي على
المسارين (Legacy الافتراضي وArena `--arena`) في debug وrelease:

- النص UTF-8: الطول والبحث والشرائح و`?` في glob تتقدم بعدّ نقاط الترميز لا البايتات.
- `نص_قص_بادئ` / `نص_قص_نهاية` / `نص_قص` تقصّ فراغات ASCII فقط وتحفظ بايتات العربية.
- `نص_ابحث_من(ن، نمط، من)` يعيد فهرس نقطة ترميز ≥ `من` أو `-1` خارج الحدود.
- `استبدال_كل` يستبدل كل تكرار؛ `نص_كرر` بعدد صحيح (count ≤ 0 يعيد نصًا فارغًا)؛
  `نص_تقسيم` يملك مصفوفة قطع (الطول قابل للقياس)؛ `نص_فاصل_إلى_أرقام` يحوّل القطع
  الصالحة ويعيد 0 للقطع غير الصالحة.
- `عشري_إلى_نص` ينسّق بـ15 رقمًا معنويًا (`0.1 + 0.2` → `0.3`).
- `نص_أكبر` / `نص_أصغر` / `نص_عكس_حالة` تحوّل حروف ASCII فقط وتترك بايتات العربية.
- `نص_يوافق` مطابق glob تكراري واعٍ بنقاط ترميز UTF-8 يدعم `*` و`?`؛ لا يتراجع
  تراجعًا كارثيًا على النمط العدائي المقاس.
- **ربط النصوص عبر `+`**: نص حرفي + نص حرفي، ومتغير + حرفي، وحرفي + متغير،
  وترابط متداخل، على المسارين.

## 2. العيب المكتشف والمُصلَح (AO-P2-S2-TEXT-DEFECT-01)

أثناء إعداد الضوابط، وقبل أي تعديل إنتاجي، سُجِّل في
`docs/compiler/AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md` أن:

- `اطبع_نص("a" + "b")` كان ينهار بـ`0xC0000005` على المسارين.
- السبب الأول: `src/mir_to_ir.rs` كان يقرر حاجة المعامل إلى `load` من شكل الاسم
  `%N`، فيحمّل مؤقت GEP (وهو `i8*`) كأنه خانة `i8**`. أُصلح باستخدام شكل
  المعامل: `Copy/Move` لموقع محلي بلا إسقاط فقط يحتاج `load`.
- السبب الثاني (Legacy فقط): `src/ast_to_mir.rs` كان يثبّت نوع ناتج كل عمليات
  الجمع الحسابية إلى `عدد`، فصار ناتج ربط النصوص `i64` وانهار الترابط المتداخل.
  أُصلح باشتقاق `نص` عندما يكون معاملا `Add` من نوع `نص`.
- الضابط 14 والطفرتان 8 و9 يثبتان الإصلاح ويمنعان عودته.

## 3. الضوابط (14/14)

الملف: `tests/p2_s2_text_controls.rs` — كل ضابط يترجم وينفّذ برنامجًا حقيقيًا
بـ`CARGO_BIN_EXE_shahin` و`src/qamar/runtime.c`، على Legacy وArena، ويقارن
stdout حرفيًا ويتحقق من نجاح الخروج وغياب `MEMORY LEAK DETECTED`.

| # | الضابط | المتوقع المقيس |
|---|---|---|
| 1 | `p2_s2_trim_ascii_whitespace_preserves_utf8` | أطوال 10/10/8، النص `أهلا بكم`، و`EMPTY_OK` |
| 2 | `p2_s2_find_from_codepoint_index_and_bounds` | 12/7/7/11/−1/−1/3 |
| 3 | `p2_s2_substring_and_length_codepoints` | 12، `أهلا`، `بالعالم` |
| 4 | `p2_s2_replace_all_and_starts_ends` | `مرحبا مرحبا مرحبا`، طول 17، بدايات/نهايات وحدود فارغة |
| 5 | `p2_s2_repeat_counts_and_utf8` | `أبأبأب`، 6، 0، 0، `ZERO_EMPTY_OK` |
| 6 | `p2_s2_case_mapping_ascii_only_preserves_arabic` | `HELLO أهلا`، `world أهلا`، `aBc أهلا` |
| 7 | `p2_s2_float_to_text_precision` | `0.3`، `1.5`، `1.25`، `100` |
| 8 | `p2_s2_split_lengths_and_numeric_split` | 4/1/1، ثم 3 و10/0/30 |
| 9 | `p2_s2_glob_star_and_question_utf8` | `*`/`?` عربية، رفض `??`، نجمة وسطية/فارغة/لاحقة |
| 10 | `p2_s2_glob_worst_case_no_backtracking` | `NO_BACKTRACK_OK`، `MATCH_OK`، `AR_QMARK_OK`، وزمن < 5s |
| 11 | `p2_s2_text_ops_cycle_stress_both_routes` | 200 دورة، `9200` و`CYCLE_DONE` |
| 12 | `p2_s2_text_locals_have_mir_drop_sites` | مواقع Drop للمحليّات النصية `ص`/`ت`/`ك` |
| 13 | `p2_s2_routes_parity_on_combined_text_pipeline` | خط أنابيب نصي مركّب متطابق على المسارين |
| 14 | `p2_s2_literal_concat_both_routes` | `[مرحبا]`، `أهلا بكم`، `قل أهلا`، `ABجد`، `[نص]` |

### القياس

- debug: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s2_controls_debug3.log`).
- release: **14 passed; 0 failed; 0 ignored** (`%TEMP%\p2_s2_controls_release2.log`).

### الاختبارات المثبِّتة المجاورة (ضمن السلسلة الكاملة debug)

| الهدف | debug |
|---|---|
| `e10_collection_contracts` | 9 passed; 0 failed |
| `ao_g2_diag_diff_10_rows` | 2 passed; 0 failed |
| `m5_diagnostic_surface_baseline` | 5 passed; 0 failed |
| `stdlib_authority_axis` | 6 passed; 0 failed |
| `stdlib_unsupported_boundary` | 7 passed; 0 failed |
| `ownership_signature_axis` | 9 passed; 0 failed |
| `p2_real_programs_e2e` | 10 passed; 0 failed |
| `p3_net_sync_e2e` | 3 passed; 0 failed |
| `p3_http_concurrency_fmt_e2e` | 3 passed; 0 failed |

## 4. بوّابة الطفرات (killed 9/9، restored 9/9)

الكتالوج: `tools/mutations/p2-s2-text-2026-12-22.json` · التقرير:
`target/mutation_gate/report-p2-s2-text.json`.

| الطفرة | الملف | الفشل | القاتلون المطابقون | الاستعادة |
|---|---|---|---|---|
| `p2s2-glob-question-disabled` | `src/qamar/runtime.c` | 2 | 2 | بايت-مطابق |
| `p2s2-glob-star-disabled` | `src/qamar/runtime.c` | 4 | 4 | بايت-مطابق |
| `p2s2-find-from-byte-index` | `src/qamar/runtime.c` | 2 | 2 | بايت-مطابق |
| `p2s2-double-to-text-precision` | `src/qamar/runtime.c` | 3 | 3 | بايت-مطابق |
| `p2s2-upper-ascii-disabled` | `src/qamar/runtime.c` | 2 | 2 | بايت-مطابق |
| `p2s2-trim-whole-disabled` | `src/qamar/runtime.c` | 4 | 3 | بايت-مطابق |
| `p2s2-repeat-negative-count` | `src/qamar/runtime.c` | 2 | 2 | بايت-مطابق |
| `p2s2-literal-concat-eager-load` | `src/mir_to_ir.rs` | 1 | 1 | بايت-مطابق |
| `p2s2-legacy-concat-result-typed-number` | `src/ast_to_mir.rs` | 1 | 1 | بايت-مطابق |

كل طفرة تكسر ضابطًا مسجلًا واحدًا على الأقل وتُستعاد بصمة الملف بايتًا ببايت
(SHA-256 قبل == بعد). طفرة `trim-whole-disabled` كسرت أربعة ضوابط، ثلاثة منها
مسجّلة كقاتلة صراحةً.

## 5. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **311 سطر `test result:`،
  4951 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s2.log`، 1899.4s).
- **release:** قيد التشغيل؛ يُسجَّل هنا بعد اكتماله من `%TEMP%\full_chain_release_p2_s2.log`.

## 6. البصمات

| الملف | SHA-256 |
|---|---|
| `src/ast_to_mir.rs` | `281CCF4BAC2A67881DEFC0C670715C999215A832452E97E824CD9038578D0B56` |
| `src/mir_to_ir.rs` | `A330AFB5735F60D78654BCB92D6FC4224B2BA9D65A855414AD4B030E004CC24B` |
| `src/qamar/runtime.c` | `1BDAB905DA6ECA9446B8634E850D7851371751390BFE32BAB8BC17EFEBBA26F8` |
| `tests/p2_s2_text_controls.rs` | `D7AFECCBA0705481FE95D3CBAFE6A0E3542E6EA6ED517DF88D3787A0B480594C` |
| `tools/mutations/p2-s2-text-2026-12-22.json` | `7A3732429E95293E3404A2238D989C699B8694000A4F67B14624CB8F06402095` |
| `docs/compiler/AO-P2-S2-TEXT-PREREG-01.md` | `73C700476CEA1E8A8FFC13863778C740CDADF9DD849F6016A0E8DAE8DA45EF3D` |
| `docs/compiler/AO-P2-S2-TEXT-DEFECT-01-LITERAL-CONCAT.md` | `6F246EB8654083D4B959F59C19E31689D11759E5D9A7A62895BAA97744D39C21` |

## 7. الحدود المعلنة (مقيسة، لا مُخفَّفة)

- **كاشف التسريب غير مُفعَّل في الملفات التنفيذية المولَّدة:** لا استدعاء لـ
  `shahin_init_memory` في IR المولَّد، لذا `atexit(shahin_check_leaks)` خامل.
  الضوابط تتحقق من غياب رسالة `MEMORY LEAK DETECTED` ومن ثبات دورة 200 تكرار،
  وتتحقق من مواقع Drop في MIR (الضابط 12)، لكنها **لا تدّعي** توازن كومة شاملًا.
- بعض دوال S2 في `runtime.c` تستخدم `malloc/free` مباشرة غير المتتبَّع
  (`shahin_str_repeat`, `shahin_str_upper/lower/swap_case`, `shahin_str_trim*`)،
  فحتى تفعيل الكاشف لاحقًا سيغطي مجموعة جزئية.
- **`مصفوفة_احصل` على `نص_تقسيم` (array<string>) مرفوض بـ`E20004`** («لا يمكن
  استخدام 'مصفوفه_احصل' مع عناصر تملك موارد»)؛ لذلك يقيس الضابط 8 أطوال التقسيم
  وقيم `نص_فاصل_إلى_أرقام` العددية، ولا يقرأ عناصر مصفوفة نصوص خام.
- **عدم التراجع الكارثي** مثبَّت تجريبيًا على النمط العدائي `a*a*a*a*a*c` مقابل
  سلسلة طويلة (زمن < 5s)، وليس برهانًا صوريًا على كل الأنماط.
- `commit`/`push` ممنوعان بلا إذن صريح؛ لا `VERIFY_OK` للشجرة الحية، والتجميد
  الفيزيائي التالي يُسجَّل في `MILESTONE_P2_S2.md`.
