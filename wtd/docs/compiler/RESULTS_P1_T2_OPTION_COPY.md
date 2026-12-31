# RESULTS — P1/T2: `Option<T>` / `Result<T, E>` Copy (L-01)

**التاريخ:** 2026-12-17 · **الشريحة:** P1 / T2 (L-01) · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

في `SemanticArena::type_properties_for_kind` (`src/semantic_arena.rs:2018`):

- `Optional(inner)` — `is_copy = is_copy(inner)` (`:2070`)، و`is_drop` مشتق من الحمولة.
- `Result(ok, err)` — `is_copy = is_copy(ok) && is_copy(err)` (`:2081`).

أي أن `خيار<T>` و`نتيجه<T,E>` منسوخان فقط إذا كانت كل حمولة منسوخة؛ وإلا فهما
ملكيان يُستهلكان عند أول نقل. هذا يغلق فجوة **L-01** («`Option<T>` not Copy in
TypePropertyMap») سلوكيًا عبر مسار الملكية الكامل.

## 2. الضوابط (10/10)

الملف: `tests/p1_t2_option_copy_controls.rs` — المسار:
lexer → parser → normalizer → convert → SemanticArena → OwnershipPass → ArenaToMir.

| # | الضابط | المتوقع |
|---|---|---|
| 1 | `t2_option_number_copy_assignment_reuse_accepted` | `خيار<عدد>` يُنسخ ويُعاد استخدامه |
| 2 | `t2_option_number_double_match_accepted` | مطابقة مزدوجة لا تستهلك `خيار<عدد>` |
| 3 | `t2_option_number_after_function_return_copy_accepted` | عائد دالة `خيار<عدد>` يُنسخ عند المستدعي |
| 4 | `t2_option_string_move_assignment_rejected` | `خيار<نص>` يُنقل، والاستخدام التالي مرفوض |
| 5 | `t2_option_string_double_match_rejected` | مطابقة ثانية لـ`خيار<نص>` مرفوضة |
| 6 | `t2_nested_option_number_copy_accepted` | `خيار<خيار<عدد>>` منسوخ |
| 7 | `t2_nested_option_string_move_rejected` | `خيار<خيار<نص>>` ملكي |
| 8 | `t2_result_copy_payloads_assignment_reuse_accepted` | `نتيجه<عدد، عدد>` منسوخ |
| 9 | `t2_result_owned_error_move_rejected` | `نتيجه<عدد، نص>` ملكي بسبب حمولة الخطأ |
| 10 | `t2_result_owned_ok_move_rejected` | `نتيجه<نص، عدد>` ملكي بسبب حمولة النجاح |

الرفض في الضوابط 4/5/7/9/10 مُقيَّد بأن يكون تشخيص ملكية/نقل (أو `used after move`
من مدقق MIR)، لا خطأ تحليل أو نوع.

القياس:

- debug: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t2_debug.log`، وداخل السلسلة
  الكاملة `%TEMP%\full_chain_debug_p1_t2.log`).
- release: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t2_e10_e19_release.log`).

**شفافية:** الضابط 9 يُرفض عبر مدقق MIR (`Local 0 used after move`) بينما الآخرون عبر
تشخيص ملكية عربي؛ وُسّع شرط الرفض ليغطي الصيغتين بدل تخفيف العتبة.

## 3. بوّابة الطفرات (killed 4/4، restored 4/4)

الكتالوج: `tools/mutations/p1-t2-2026-12-17.json` · التقرير: `target/mutation_gate/report.json`
· السجل: `%TEMP%\p1_t2_mutation_gate.log`.

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t2-optional-copy-always-on` | ضوابط `خيار<نص>` الثلاثة | 3 | بايت-مطابق |
| `t2-optional-copy-always-off` | ضوابط `خيار<عدد>` الأربعة | 4 | بايت-مطابق |
| `t2-result-copy-ignores-error-payload` | `t2_result_owned_error_move_rejected` | 1 | بايت-مطابق |
| `t2-result-copy-ignores-ok-payload` | `t2_result_owned_ok_move_rejected` | 1 | بايت-مطابق |

## 4. E10–E19

| الوضع | الأهداف | النتيجة |
|---|---|---|
| debug | E10…E19 | **159 ناجحًا، 0 فاشل، 1 متجاهَل** (`%TEMP%\p1_t2_e10_e19_debug.log`) |
| release | E10…E19 + T2 | **168 ناجحًا، 0 فاشل، 1 متجاهَل** (`%TEMP%\p1_t2_e10_e19_release.log`) |

المتجاهَل هو `e16_11` المُعلَن بحدّه المقيس سابقًا.

## 5. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **301 سطر `test result:`، 4818 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`cargo-exit=0`، السجل `%TEMP%\full_chain_debug_p1_t2.log`).
  الزيادة عن جولة T3 هي هدف T2 الجديد وضوابطه العشرة (4808 → 4818).

## 6. البصمات

| الملف | SHA-256 |
|---|---|
| `tests/p1_t2_option_copy_controls.rs` | `2E5416CB55D63240593D237B5F2681A2879AE4B9A1F072232D4C18F85481DD9F` |
| `src/semantic_arena.rs` | `0B2403155E041CCE77C1BF5E46606C68063E045879B0C67CE9C0AB36675DC15E` |
| `tools/mutations/p1-t2-2026-12-17.json` | `802ED167F8D8FB4BDE3D410BC4C996E10407955660AD366AE2AFAF8331DFFC8D` |

نسخة فيزيائية مجمّدة بعد خضرة debug+release: `%TEMP%\shahin_snap_live7_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live7_hashes.txt`:
**560 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **560/560** (`diff_count=0`).

## 7. الحكم

- T2 مغلقة بالضوابط والطفرات وحزمة E10–E19 في debug وrelease؛ لم تتغير شيفرة إنتاجية
  في هذه الشريحة (اشتقاق Copy كان قائمًا؛ الجديد تثبيت سلوكه وقتل طفراته).
- P1 يبقى مفتوحًا لبقية الشرائح (T1/T5).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
