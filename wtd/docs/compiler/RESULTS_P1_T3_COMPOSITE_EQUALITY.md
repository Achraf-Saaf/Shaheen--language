# RESULTS — P1/T3: مقارنات الأنواع المركبة (`==`)

**التاريخ:** 2026-12-17 · **الشريحة:** P1 / T3 (F-01) · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

مقارنات `==`/`!=`/`<`/`>`/`<=`/`>=` في `SemanticArena`:

- فحص التوافق: `src/semantic_arena.rs:12293`
  (`if !lt_unresolved && !rt_unresolved && lt != rt { ... }`) — يرفض الأنواع المركبة غير
  المتطابقة (اختيار/نتيجة/هيكل/متشكّل) بعد استقرار النوعين، ويقبل المتماثلة (بما فيها
  المتداخلة مثل `خيار<نتيجة<عدد، نص>>`).
- نوع الناتج: `src/semantic_arena.rs:9119` — نتيجة المقارنة `Boolean`، فتصلح شرطًا مباشرًا
  لعبارة `إذا`.

## 2. الضوابط (10/10)

الملف: `tests/t3_composite_equality_controls.rs` (7 ضوابط سابقة + 3 جديدة):

1. `t3_option_same_accepted`
2. `t3_option_mismatched_rejected`
3. `t3_result_same_accepted`
4. `t3_result_cross_constructor_rejected`
5. `t3_struct_same_accepted`
6. `t3_struct_mismatched_rejected`
7. `t3_fail_closed_diagnostic_present`
8. **`t3_nested_option_result_same_accepted`** (جديد) — تطابق كامل عبر طبقتين متداخلتين.
9. **`t3_result_payload_mismatch_rejected`** (جديد) — نفس الباني وعدد الوسائط، حمل مختلف: رفض.
10. **`t3_comparison_result_is_boolean_in_condition`** (جديد) — المقارنة تصلح شرطًا لـ`إذا`.

القياس:

- debug: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t3_expanded_debug.log`،
  وأيضًا داخل السلسلة الكاملة `%TEMP%\full_chain_debug_p1_t3.log`).
- release: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t3_release.log`).

**شفافية:** تحت طفرة `t3-comparison-accept-all` بقي الضابط
`t3_result_payload_mismatch_rejected` أخضر (4 قاتلات فقط من أصل 5 مرشَّحة)، ما يعني أن
رفضه يتحقق قبل/خارج فحص المقارنة نفسه (على مستوى الإسناد/التحقق من النوع)؛ لم يُغيَّر
الضابط ولا العتبة، والطعنة ما زالت مقتولة بضوابط أخرى. كما أن
`t3_comparison_result_is_boolean_in_condition` يسقط أيضًا تحت طفرة الرفض الشامل لأنه
يستخدم مقارنة صحيحة قبل فحص `إذا`؛ قتلُه لطفرة `t3-comparison-result-number` منفردًا
هو الدليل على تثبيته لنوع الناتج `Boolean`.

## 3. بوّابة الطفرات (killed 3/3، restored 3/3)

الكتالوج: `tools/mutations/p1-t3-2026-12-17.json` · التقرير: `target/mutation_gate/report.json`
· السجل: `%TEMP%\p1_t3_mutation_gate.log`.

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t3-comparison-accept-all` (إلغاء شرط `lt != rt`) | `t3_option_mismatched_rejected`, `t3_result_cross_constructor_rejected`, `t3_struct_mismatched_rejected`, `t3_fail_closed_diagnostic_present` | 4 | بايت-مطابق |
| `t3-comparison-reject-all-resolved` (فرض الرفض على كل مستقر) | `t3_option_same_accepted`, `t3_result_same_accepted`, `t3_struct_same_accepted`, `t3_nested_option_result_same_accepted`, `t3_comparison_result_is_boolean_in_condition` | 5 | بايت-مطابق |
| `t3-comparison-result-number` (نوع الناتج `Number` بدل `Boolean`) | `t3_comparison_result_is_boolean_in_condition` | 1 | بايت-مطابق |

## 4. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **300 سطر `test result:`، 4808 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`cargo-exit=0`، السجل `%TEMP%\full_chain_debug_p1_t3.log`).
  الزيادة عن جولة T4 السابقة هي الضوابط الثلاثة الجديدة فقط (4805 → 4808).
- **release (شريحة T3):** `t3_composite_equality_controls` — 10/10
  (`%TEMP%\p1_t3_release.log`).

## 5. البصمات

| الملف | SHA-256 |
|---|---|
| `tests/t3_composite_equality_controls.rs` | `B65012EB78730401A9C13B6EFBB61918127AB54D88659BCB10FEAD959B9A157B` |
| `src/semantic_arena.rs` | `0B2403155E041CCE77C1BF5E46606C68063E045879B0C67CE9C0AB36675DC15E` |
| `tools/mutations/p1-t3-2026-12-17.json` | `276663E6A3817C9FA4C2A0C4040007860DAECBD31F8DCB61B355E9D8ADC800A2` |

نسخة فيزيائية مجمّدة بعد خضرة debug+release: `%TEMP%\shahin_snap_live6_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live6_hashes.txt`:
**559 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **559/559** (`diff_count=0`).

## 6. الحكم

- T3 مغلقة بالضوابط والطفرات؛ لم تتغير شيفرة إنتاجية في هذه الشريحة (فحص التوافق ونوع
  الناتج كانا قائمين؛ الجديد تثبيت الحالات المتداخلة وحمل النتيجة وشرط `إذا` وقتل الطفرات).
- P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T5).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
