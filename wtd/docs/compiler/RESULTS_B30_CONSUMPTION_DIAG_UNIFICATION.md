# RESULTS — #30: توحيد تشخيص سطح الاستهلاك (E30003)

**التاريخ:** 2026-12-29 · **الشريحة:** #30 المستقلة (عقد بتسجيل مسبق مجمّد) ·
**الحالة:** الشريحة مغلقة قياسًا على الشجرة الحية وقت التوثيق؛ **P4 غير مغلقة
(S5 مغلقة؛ يتبقى E2E اليدوي في Tauri وتوسيع سطح LSP)** و**P5 لم تبدأ** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` يبقى ساريًا**.

## 1. ما بُني

- `src/ownership_context.rs` (التغيير الإنتاجي الجوهري الوحيد):
  - `OwnershipDiagKind::UseAfterMove::code()` يعيد `"E30003"`
    (`error_codes::OWN_USE_AFTER_MOVE` القائم) بدل `"E-USE-AFTER-MOVE"`.
    الرموز الأخرى تبقى كما هي: `E-USE-AFTER-PARTIAL-MOVE`،
    `E-BORROW-CONFLICT`، `E-DANGLING-REFERENCE`، `E-UNKNOWN-NAME`،
    `E-OWNERSHIP`.
  - إضافة `pub fn message_key(self) -> &'static str` (مفتاح داخلي ASCII
    kebab-case؛ عقد D-2 §1): `use-after-move`, `use-after-partial-move`,
    `borrow-conflict`, `dangling-reference`, `unknown-name`,
    `ownership-other`. لا حقل جديد على `OwnershipDiagnostic` (يبقى 3 حقول)
    ولا تغيير على wire schema v1.
  - توسيع `classify()` بشرطين فقط على ذراع `UseAfterMove`:
    `"نقل داخل جسم حلقة"` و`"منقول ولا يمكن استخدامه"` (رسالتا
    `ownership_pass.rs:311` و`:1772`). `"بعد نقل حقل منه"` لا يُطابَق
    (يبقى `Other`/`E-OWNERSHIP`)، و`UseAfterPartialMove` يبقى كما هو.
- `src/lsp/lint.rs`: تعليق فقط في السطر 10 (`E-USE-AFTER-MOVE` → `E30003`).
  Stage 1/2 كما هما؛ Stage 3 يرث `od.code()` دون تعديل.
- **لم تُلمس** ملفات M6 المحمية: `src/ownership_gate.rs`،
  `src/ownership_pass.rs`، `src/ast_to_mir.rs`، `src/arena_to_mir.rs`؛ ولا
  `src/main.rs`/`src/semantic*`/`src/diagnostic*.rs`.
- طبقة البوابة `OGA-UAM-USE`/`OGA-UAM` تبقى مساحة ثابتة منفصلة (D-2 §6)
  وموثّقة في `SECURITY_MODEL.md`.

## 2. قبل/بعد على corpus القياس (Legacy CLI / Arena CLI / `--check --json`)

| probe | قبل (Legacy) | بعد (Legacy) | قبل (Arena) | بعد (Arena) | بعد (`--check --json`) |
|---|---|---|---|---|---|
| `p1_condmove` | gate `[OGA-UAM-USE]` فقط | gate `[OGA-UAM-USE]` فقط (لا `E30003`) | `[E-USE-AFTER-MOVE]` | `[E30003]` | `E30003` |
| `p2_direct` | `[errorE30003]` | `[errorE30003]` | `[E-USE-AFTER-MOVE]` | `[E30003]` (السطر 4، العمود 14) | `E30003` (3, 9) |
| `p3_double_rel` | gate `[OGA-UAM-USE]` فقط | كما هو | رفض بوابة فقط | كما هو | `rc=0`, `[]` |
| `p4_field` | `[errorE30003]` | `[errorE30003]` | `[E-OWNERSHIP]` | `[E30003]` مع نص الحقل الحرفي `الحقل 'اول' منقول ولا يمكن استخدامه (السطر 5، العمود 14)` | `E30003` |
| `f3_array` | `[errorE30003]` | `[errorE30003]` | NLL: `[E-USE-AFTER-MOVE]` | NLL: `[E30003]` | `rc=0`, `[]` (حدّ معلن) |
| `loop` | `[errorE30003]` | `[errorE30003]` | `[E-OWNERSHIP]` | `[E30003]` (نفس الرسالة الحرفية، العقدة 6) | `E30003` |
| `partwholeuse` | `[errorE20004]` | كما هو | رفض دلالي/`E-OWNERSHIP` | كما هو | `E-SEMANTIC` + `E-OWNERSHIP` |
| `partwholemove` | `[errorE30001]` | كما هو | `[E-OWNERSHIP]` | `[E-OWNERSHIP]` | `E-OWNERSHIP` |
| `partial_sibling` | مقبول `rc=0` | كما هو | مقبول `rc=0` | كما هو | `rc=0`, `[]` |
| `dangling_return` (`-> &عدد`) | — | — | `[E-OWNERSHIP]` | `[E-OWNERSHIP]` | `E-OWNERSHIP` |

- `--check --json` وLSP (`lint::analyze`) يتشاركان `code` نفسه؛ فحص المسارين
  (default و`--arena`) أعطى مخرجات JSON متطابقة بايتيًا لنفس المصدر/المسار.
- شكل الرمز يختلف بين العارضين عمدًا: Legacy يطبع `[errorE30003]` وArena
  يطبع `[E30003]`؛ الرمز الداخلي `E30003` واحد، ولا تغيير على
  `DiagnosticRenderer`.

## 3. الضوابط الجديدة — `tests/b30_consumption_diag_unification_controls.rs`

13/13 تطابق أسماء ضوابط التسجيل المسبق §2:

| # | الاختبار | النتيجة (debug) | النتيجة (release) |
|---|---|---|---|
| 1 | `b30_legacy_semantic_uam_is_e30003` | pass | pass |
| 2 | `b30_arena_walk_uam_is_e30003` | pass | pass |
| 3 | `b30_conditional_gate_layer_stays_oga_and_arena_is_e30003` | pass | pass |
| 4 | `b30_field_use_after_partial_move_is_e30003_on_both_routes` | pass | pass |
| 5 | `b30_loop_move_is_e30003_on_both_routes` | pass | pass |
| 6 | `b30_array_call_argument_nll_line_is_e30003` | pass | pass |
| 7 | `b30_check_json_identity_is_e30003_on_both_routes` | pass | pass |
| 8 | `b30_check_json_schema_v1_is_unchanged` | pass | pass |
| 9 | `b30_identity_table_codes_and_message_keys` | pass | pass |
| 10 | `b30_classifier_expansion_and_negative_boundary` | pass | pass |
| 11 | `b30_partial_and_whole_boundaries_remain_e_ownership` | pass | pass |
| 12 | `b30_old_code_absent_from_every_consumption_surface` | pass | pass |
| 13 | `b30_fail_closed_no_artifact_on_every_e30003_refusal` | pass | pass |

- **debug:** `test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.97s` — `11.97s`.
- **release:** `test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.58s` — `11.58s`.

## 4. المثبِّتات المحدَّثة (10 ملفات؛ بلا تخفيف عتبة)

| الملف | التغيير | السبب |
|---|---|---|
| `tests/phase4_ownership_display.rs` | الكود المتوقع `E30003` + تأكيد `message_key == "use-after-move"`؛ اختبار `Other`/`E-OWNERSHIP` كما هو | العقد §1.5 + D-2 |
| `tests/tooling_agreement.rs` | الكود المتوقع للـcorpus `E30003` | الرمز الموحّد |
| `tests/dx2_lsp_gates.rs` | `use_after_move_positioned` يتوقع `E30003` | الرمز الموحّد |
| `tests/ownership_security_master.rs` | 117/189/196/203/349 + 131/246/356 → `E30003`؛ 253/311 (whole-struct بعد partial / dangling return) تبقى `E-OWNERSHIP` | العقد §1.5 |
| `tests/arena_loop_scope_drop.rs` | `[E30003]` + `بعد نقله` بلا Debug repr | الرمز الموحّد |
| `tests/arena_nll_partial_drop_coverage.rs` | علامة Arena `E30003`؛ علامة Legacy `OGA-UAM-USE` كما هي | العقد §1.5 |
| `tests/p2_s1_collections_controls.rs` | مرشّح walk `E30003` | الرمز الموحّد |
| `tests/b26_remaining_obstacles_controls.rs` | C03: Legacy `[OGA-UAM-USE]` وبلا `[E30003]`؛ Arena `[E30003]` وبلا `[OGA-UAM-USE]` | بوابتان/مساحتان معلنتان |
| `tests/b27_ownership_census_controls.rs` | صفوف Arena M02/M03/M06/B05/A05 → `E30003`؛ `collect_codes` يتعلم `E`+5 أرقام؛ المجاميع 40/26/0/0/0/66 كما هي | الرمز الموحّد |
| `tests/b28_ownership_defects_controls.rs` | F3 Arena `E30003` + `collect_codes` لـ`E`+5 أرقام؛ Legacy `errorE30003` كما هو | الرمز الموحّد |

- تشغيل المثبِّتات المحدَّثة (debug): 10/10 `test result: ok` بلا فشل — 107 ناجحًا، 0 فاشل، 1 متجاهل (14، 9+1 متجاهل، 14، 8، 10، 12، 7، 28، 3، 2).
- تشغيل المثبِّتات المحدَّثة (release): 10/10 `test result: ok` بلا فشل — 107 ناجحًا، 0 فاشل، 1 متجاهل (14، 9+1 متجاهل، 14، 8، 10، 12، 7، 28، 3، 2).
- اختبارات حسّاسة لم تُعدَّل وبقيت خضراء في السلسلتين: `ao_g2_diag_diff_10_rows`،
  `m5_diagnostic_surface_baseline` (عتبات 34/25/3 و22/8)، `stdlib_unsupported_boundary`،
  `stdlib_authority_axis`، `ownership_signature_axis`، `e10_collection_contracts`،
  `p2_s2/s3/s4_controls`، `e30003_diagnostic_cells`، `ownership_adversarial`،
  `p4_s1_lsp_contract_controls` — التفاصيل في §6.

## 5. بوابة الطفرات — `tools/mutations/b30-consumption-diag-unification-2026-12-29.json`

كتالوج مجمّد (SHA-256
`CC775658A97CE87AAA44BC54AB4B5026DCABE50C2214818ABC2523FBD091CE10`)،
6 طفرات على `src/ownership_context.rs`؛ `--verify-only` 6/6 OK قبل التشغيل.

| الطفرة | القاتل | النتيجة |
|---|---|---|
| `b30-use-after-move-code-kept-kebab` | `b30_arena_walk_uam_is_e30003` | KILLED · restore=ok |
| `b30-classify-field-message-not-uam` | `b30_field_use_after_partial_move_is_e30003_on_both_routes` | KILLED · restore=ok |
| `b30-classify-loop-message-not-uam` | `b30_loop_move_is_e30003_on_both_routes` | KILLED · restore=ok |
| `b30-classify-widens-whole-struct-boundary` | `b30_classifier_expansion_and_negative_boundary` | KILLED · restore=ok |
| `b30-message-key-drifted` | `b30_identity_table_codes_and_message_keys` | KILLED · restore=ok |
| `b30-display-invents-wording-for-field-and-loop` | `b30_field_use_after_partial_move_is_e30003_on_both_routes` | KILLED · restore=ok |

الملخص: **6/6 KILLED، 6/6 استعادة بايت-مطابقة (`restore_ok=true`، `--verify-only` 6/6 OK)**؛ تقرير JSON في `target/mutation_gate/b30-report.json`.

## 6. السلسلتان الكاملتان (من أسطر `test result:` فقط)

- **debug:** `cargo test --offline -j 2` — 333 سطر نتيجة، 5131 ناجحًا، 0 فاشل، 51 متجاهلًا (rc=0، 2376.3s) (السجل `%TEMP%\opencode\sh30\full_chain_debug_b30.log`).
- **release:** `cargo test --offline --release -j 2` — 333 سطر نتيجة، 5126 ناجحًا، 0 فاشل، 51 متجاهلًا (rc=0، 7030.8s) (السجل `%TEMP%\opencode\sh30\full_chain_release_b30.log`).
- الاختبارات الحسّاسة المذكورة في §4 كلها خضراء في الوضعين (لا فشل ولا تجاهل جديد غير القائم).
- أي فشل ظهر أثناء التشغيل موثّق أدناه دون تخفيف عتبة: المحاولة الأولى لسلسلة debug (06:37) أُجهضت أثناء الترجمة حين أُنهيت عمليات وكلاء آخرين متزامنين (قُتل `rustc` الخاص بـ`e19_option_result_contract` قبل اكتمال بنائه)؛ بعد إيقاف الوكيلين الآخرين (Codebuff وDevin) بالكامل أُعيد التشغيل فاكتملت السلسلتان أدناه بلا أي فشل. لا تغيير كود ولا تخفيف عتبة.

## 7. التجميد

- **المجمّد:** `%TEMP%\shahin_snap_live24_20261229` · **البيان:** `%TEMP%\snap_live24_hashes_20261229.txt`.
- **العدد:** **613/613** ملف `.rs`؛ `verify`: `expected=613 snapshot=613 live=613` و`diff_count=0` و**`VERIFY_OK`**.
- المستثنى من البيان: `.git`، `target`، toolchains (`clang+llvm-...`، `w64devkit`، `dummy_libs`، `Lang`، `test-tmp`) كما في `freeze_snapshot.py`.
- `VERIFY_OK` يخصّ النسخة المجمّدة المعتمدة فقط؛ لا `commit`/`push` بدون إذن صريح منفصل لكلٍّ منهما.

## 8. خريطة توافق R5

- `E-USE-AFTER-MOVE` (على LSP/JSON/Arena CLI) → **`E30003`**. أي عميل يطابق النص القديم
  يجب أن ينتقل إلى `E30003`؛ لا يُصدر السطح القديم بعد الآن (ضابط 12 يفحص absence على
  كل corpus القياس).
- `OGA-UAM-USE`/`OGA-UAM`: مساحة بوابة ثابتة منفصلة لا تُترجم؛ Legacy gate-only (مثل
  `p1_condmove`، `p3_double_rel`) يبقى `[OGA-UAM-USE]`، و`--check --json` له `[]` كما كان.
- `E-OWNERSHIP`: يبقى للحدود المعلنة (whole-struct بعد partial move، dangling return،
  رسائل محرّك غير معروفة)؛ `E-USE-AFTER-PARTIAL-MOVE` يبقى `UseAfterPartialMove`.
- `--check --json` schema v1 بلا تغيير (`code/severity/message/range/source` فقط،
  `version == 1`)؛ لا `message_key` على السلك (مؤجل إلى M5/R5).

## 9. الحدود المعلنة (بلا تخفيف)

- `E-USE-AFTER-PARTIAL-MOVE` يبقى لـ`UseAfterPartialMove` (بند D-8 المفتوح).
- `Other`/`E-OWNERSHIP` يبقى للرسائل غير المعروفة، ومنها whole-struct-after-field-move
  (`ownership_pass.rs:1514`) وdangling-return على Arena (B27 M10/B09).
- طبقة البوابة `OGA-*` مساحة ثابتة منفصلة وموثّقة؛ ملفات M6 لم تُلمس.
- `partwholeuse` يبقى `E-SEMANTIC` + `E-OWNERSHIP`؛ `partial_sibling` يبقى مقبولًا؛
  `p3_double_rel` و`f3_array` يبقيان JSON `rc=0, []`.
- `message_key` داخلي في هذه الشريحة؛ لا تغيير wire ولا `ErrorCode` جديد.
- `P4` غير مغلقة (S5 مغلقة؛ يتبقى E2E اليدوي في Tauri وتوسيع سطح LSP)، `P5` لم تبدأ، و`CAUTION` لم تُرفع (شروط
  `P0_GATE_DECISION_B28.md` §5: المراجعة المستقلة، الاختبار الخصومي/fuzzing، والبناء
  الموقّع/المتكرر ما زالت غير محققة؛ الشرط 3 عُولج بهذه الشريحة).

## 10. ملفات الشريحة

الإنتاج: `src/ownership_context.rs`، `src/lsp/lint.rs` (تعليق).
الاختبارات: `tests/b30_consumption_diag_unification_controls.rs` (جديد) +
المثبِّتات العشرة في §4.
العقد: `docs/compiler/AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md`
(SHA-256 `AB0182DE5C09AC6A571ACB3CC65B3F6AB069A9A4BD6AB5FC2B2CDA18ECA691D8`).
الطفرات: `tools/mutations/b30-consumption-diag-unification-2026-12-29.json`
(SHA-256 `CC775658A97CE87AAA44BC54AB4B5026DCABE50C2214818ABC2523FBD091CE10`).
التوثيق المحدَّث: هذا الملف، `MILESTONE_B30.md`، `docs/compiler/STATUS.md`،
`TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`، `SECURITY_MODEL.md`،
`BOUNDARIES_E1_E2_B29.md` (E2.5)، وملحق `P0_GATE_DECISION_B28.md` (§7).
