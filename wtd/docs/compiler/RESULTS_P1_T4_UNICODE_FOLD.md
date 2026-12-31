# RESULTS — P1/T4: Unicode fold في أسماء الدوال

**التاريخ:** 2026-12-17 · **الشريحة:** P1 / T4 (F-02) · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

الطيّ يحدث في نقطة واحدة: `Lexer::normalize_char` (`src/lexer.rs:562`):

| المصدر | المطوي إليه | الضابط |
|---|---|---|
| `أ` / `إ` / `آ` | `ا` | `fold_hamza_forms_to_plain_alef` |
| `ة` | `ه` | `fold_taa_marbuta_to_haa` |
| `ى` | `ي` | `fold_alef_maqsura_to_yaa` |

الحركات (harakat) تُحفظ كما هي، والأرقام العربية-الهندية في استمرار المعرّف تُطوى إلى ASCII.
الطيّ يسبق البحث في جدول الكلمات المحجوزة، فلا يهرب معرّف مطوي من كلمة محجوزة.

## 2. الضوابط (10/10)

الملف: `tests/arabic_fold_roundtrip.rs` (8 ضوابط سابقة + 2 جديدان):

1. `fold_taa_marbuta_to_haa`
2. `fold_hamza_forms_to_plain_alef`
3. `fold_alef_maqsura_to_yaa`
4. `keyword_recognition_happens_after_folding`
5. `variant_identifiers_intern_to_one_symbol_id`
6. `variant_function_declaration_uses_folded_name`
7. `variant_spelling_is_pipeline_equivalent_to_canonical`
8. `declaration_and_reference_with_different_spellings_still_resolve`
9. **`fold_preserves_harakat`** (جديد)
10. **`arabic_indic_digits_fold_to_ascii_inside_identifiers`** (جديد)

القياس:

- debug: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t4_expanded_debug2.log`).
- release: **10 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t4_release.log`)، ومعه
  `e1_inst_and_unicode` **17/17**.

**شفافية:** المحاولة الأولى للضابط الجديد (10) توقعت `نتيجة23` حرفيًا، فكشف الاختبار أن `ة`
تُطوى إلى `ه` داخل المعرّف نفسه؛ صُحّح توقع الاختبار إلى `نتيجه23`، ولم تُغيَّر الشيفرة ولا العتبة.

## 3. بوّابة الطفرات (killed 3/3، restored 3/3)

الكتالوج: `tools/mutations/p1-t4-2026-12-17.json` · التقرير: `target/mutation_gate/report.json`
· السجل: `%TEMP%\p1_t4_mutation_gate.log`.

| الطفرة | القاتل | الفشل | الاستعادة |
|---|---|---|---|
| `t4-hamza-fold-off` (`أ/إ/آ → أ`) | `fold_hamza_forms_to_plain_alef`, `keyword_recognition_happens_after_folding` | 3 | بايت-مطابق |
| `t4-taa-marbuta-fold-off` (`ة → ة`) | `fold_taa_marbuta_to_haa`, `variant_function_declaration_uses_folded_name`, `variant_spelling_is_pipeline_equivalent_to_canonical` | 5 | بايت-مطابق |
| `t4-alef-maqsura-fold-off` (`ى → ى`) | `fold_alef_maqsura_to_yaa` | 1 | بايت-مطابق |

## 4. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **300 سطر `test result:`، 4805 ناجحًا،
  0 فاشل، 51 متجاهَلًا** (`cargo-exit=0`، السجل `%TEMP%\full_chain_debug_p1_t4.log`).
  الزيادة عن جولة 2026-12-17 السابقة هي الضابطان الجديدان فقط (4803 → 4805).
- **release:** حزمة P1 التسعة أهداف (`arabic_fold_roundtrip`, `e1_inst_and_unicode`,
  `e19_option_result_contract`, `t3_composite_equality_controls`, `gen_drop_01`,
  `p1_t5_type_inference_controls`, `p1_t1_generic_arity_controls`,
  `e16_monomorphization_authority`, `e18_type_system_completion`):
  **92 ناجحًا، 0 فاشل، 1 متجاهَل** (المتجاهَل هو `e16_11` المُعلَن سابقًا) في
  **9 أسطر نتيجة** (`%TEMP%\p1_release_suite.log`).

## 5. البصمات

| الملف | SHA-256 |
|---|---|
| `tests/arabic_fold_roundtrip.rs` | `B0871FB59F1B15245D9655DDCE914F664DAE820CA7A77F57F851E0B330F6E1A2` |
| `src/lexer.rs` | `53871B302858D3C1E22572D50BF324D1B71FCD0A8A9361025C63919756BD935A` |
| `tools/mutations/p1-t4-2026-12-17.json` | `D3DAAC53C79B83821E0F04B7AE6790A766F03227933C8F790453F9EE399186AA` |

نسخة فيزيائية مجمّدة بعد خضرة debug+release: `%TEMP%\shahin_snap_live5_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live5_hashes.txt`:
**559 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **559/559** (`diff_count=0`).

## 6. الحكم

- T4 مغلقة بالضوابط والطفرات، والشيفرة الإنتاجية لم تتغير: الطيّ كان قائمًا في نقطة واحدة،
  والجديد هو تثبيت حدوده (harakat والأرقام) وضوابط قتل الطفرات.
- P1 يبقى مفتوحًا لبقية الشرائح (T1/T2/T3/T5)؛ لا ادعاء إغلاق P1.
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push`.
