# RESULTS — P1/T5: استدلال الأنواع المُوسَّع والتشخيصات العربية

**التاريخ:** 2026-12-17 · **الشريحة:** P1 / T5 · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

بوابة T5: **عينة 30 برنامجًا صالحًا بلا خطأ كاذب، مع اتفاق المسارين**، وتشخيصات عربية
دقيقة. الضوابط تقيس المسارين مستقلين عبر `route_outcomes` (Arena وLegacy) لا عبر نتيجة
`check()` المدمجة وحدها.

## 2. الضوابط (26/26)

الملف: `tests/p1_t5_type_inference_controls.rs` (19 ضابطًا سابقًا + 7 جديدة):

**الجديدة:**

| # | الضابط | ما يثبته |
|---|---|---|
| 20 | `t5_generic_call_result_is_concrete_for_annotation` | عائد الدعوة العامة `عدد` لا `Unknown` (إسناد `نص` مرفوض) |
| 21 | `t5_generic_struct_field_is_concrete_for_annotation` | حقل الهيكل العام `نص` لا `TypeVar` (إسناد `عدد` مرفوض) |
| 22 | `t5_result_constructor_payload_is_concrete_for_annotation` | حمولة `نجاح(5)` هي `عدد` (إسناد `نتيجه<نص، نص>` مرفوض) |
| 23 | `t5_array_element_type_is_concrete_for_annotation` | `[1,2,3]` هي `مصفوفة<عدد>` (إسناد `مصفوفة<نص>` مرفوض) |
| 24 | `t5_arena_generic_call_result_is_concrete` | Arena وحده يرفض تضارب عائد الدعوة العامة |
| 25 | `t5_arena_result_constructor_payload_is_concrete` | Arena وحده يرفض تضارب حمولة `نتيجة` |
| 26 | `t5_arena_generic_struct_field_is_concrete` | Arena وحده يرفض تضارب حقل الهيكل العام |

**شفافية:** الجولة الأولى من بوّابة الطفرات كشفت أن الضوابط السابقة كانت تقبل
(`ok`) دون تثبيت النوع الملموس، وأن `check()` المدمج كان يحجب طفرات Arena لأن Legacy
يرفض بدلًا منها. لذلك أُضيفت ضوابط الرفض وضوابط Arena-only؛ لم تُخفَّف أي عتبة.
طفرة المصفوفة قُتلت عبر ضابط الـNode فقط، لأن رسالة «تم العثور» ينتجها Legacy أيضًا
عند تعطيل فحص Arena؛ هذا حدّ مقيس لا ادعاء تغطية كاملة.

القياس:

- debug: **26 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t5_arena_controls_debug.log`،
  وداخل السلسلة الكاملة `%TEMP%\full_chain_debug_p1_t5.log`).
- release: **26 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t5_release.log`).

## 3. بوّابة الطفرات (killed 4/4، restored 4/4)

الكتالوج: `tools/mutations/p1-t5-2026-12-17.json` · التقرير: `target/mutation_gate/report.json`
· السجل: `%TEMP%\p1_t5_mutation_gate.log`.

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t5-array-mixed-diagnostic-disabled` | `t5_arabic_diagnostic_points_to_offending_expression_node` | 1 | بايت-مطابق |
| `t5-generic-call-inference-disabled` | `t5_arena_generic_call_result_is_concrete` | 1 | بايت-مطابق |
| `t5-result-constructor-payload-dropped` | `t5_arena_result_constructor_payload_is_concrete` | 1 | بايت-مطابق |
| `t5-generic-struct-literal-inference-disabled` | `t5_generic_struct_annotation_resolves_parametrized_name`, `t5_generic_struct_literal_infers_from_typed_binding`, `t5_generic_struct_parametrized_annotation_in_both_routes` | 4 | بايت-مطابق |

## 4. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **301 سطر `test result:`، 4825 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`cargo-exit=0`، السجل `%TEMP%\full_chain_debug_p1_t5.log`).
  الزيادة عن جولة T2 هي الضوابط السبعة الجديدة (4818 → 4825).

## 5. البصمات

| الملف | SHA-256 |
|---|---|
| `tests/p1_t5_type_inference_controls.rs` | `7C196BA9731767A20D01D392AF5FA89122E6243FFCFC77BD3E009083C088A542` |
| `src/semantic_arena.rs` | `0B2403155E041CCE77C1BF5E46606C68063E045879B0C67CE9C0AB36675DC15E` |
| `tools/mutations/p1-t5-2026-12-17.json` | `7754202FF37B0E936D73C8BDB30A298B8CFFC55C924FF02CF094BB3F6557A251` |

نسخة فيزيائية مجمّدة بعد خضرة debug+release: `%TEMP%\shahin_snap_live8_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live8_hashes.txt`:
**560 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **560/560** (`diff_count=0`).

## 6. الحكم

- T5 مغلقة بالضوابط والطفرات وعينة الـ30 في debug وrelease؛ الشيفرة الإنتاجية لم تتغير
  في هذه الشريحة (الاستدلال كان قائمًا؛ الجديد تثبيت النوع الملموس وقتل الطفرات).
- P1 يبقى مفتوحًا لشريحة **T1** فقط.
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
