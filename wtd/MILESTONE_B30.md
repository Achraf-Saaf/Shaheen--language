# MILESTONE — #30: توحيد تشخيص سطح الاستهلاك (E30003)

**التاريخ:** 2026-12-29 · **الحالة:** مغلقة قياسًا، مجمّدة محليًا دون التزام · **`CAUTION` مستمر**
**التسجيل المسبق المجمّد:** `docs/compiler/AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md`
(SHA-256 `AB0182DE5C09AC6A571ACB3CC65B3F6AB069A9A4BD6AB5FC2B2CDA18ECA691D8`)

## ما أُغلق

- **رمز واحد للاستخدام بعد النقل:** `OwnershipDiagKind::UseAfterMove::code()` يعيد
  `E30003` (`OWN_USE_AFTER_MOVE` القائم) بدل `E-USE-AFTER-MOVE`، فيظهر
  `[errorE30003]` على Legacy CLI و`[E30003]` على Arena CLI و`E30003` في
  `--check --json` وLSP. لا `ErrorCode` جديد ولا تغيير على wire schema v1.
- **هوية داخلية:** `OwnershipDiagKind::message_key()` (kebab-case) داخلية فقط
  (`use-after-move` …)، بلا حقل جديد على `OwnershipDiagnostic`.
- **توسيع محدود للمصنّف:** شرطا `"نقل داخل جسم حلقة"` و`"منقول ولا يمكن استخدامه"`
  على ذراع `UseAfterMove` فقط؛ `"بعد نقل حقل منه"` يبقى `Other`/`E-OWNERSHIP`،
  و`UseAfterPartialMove` يبقى `E-USE-AFTER-PARTIAL-MOVE`.
- **طبقة البوابة:** `OGA-UAM-USE`/`OGA-UAM` تبقى مساحة ثابتة منفصلة وموثّقة في
  `SECURITY_MODEL.md` (قسم «Diagnostic Code Ownership»).
- **ملفات M6 لم تُلمس:** `src/ownership_gate.rs`، `src/ownership_pass.rs`،
  `src/ast_to_mir.rs`، `src/arena_to_mir.rs`؛ ولا `src/main.rs`/`src/semantic*`/
  `src/diagnostic*.rs`.

## القياس

- **الضوابط:** `tests/b30_consumption_diag_unification_controls.rs` **13/13** في
  debug (11.97s) وrelease (11.58s)، بأسماء مطابقة للتسجيل المسبق §2.
- **المثبِّتات:** 10 ملفات محدَّثة بلا تخفيف أي عتبة؛ **10/10** `test result: ok`
  في debug وrelease (107 ناجحًا + 1 متجاهل قائم لكل وضع).
- **الطفرات:** `tools/mutations/b30-consumption-diag-unification-2026-12-29.json`
  (SHA-256 `CC775658A97CE87AAA44BC54AB4B5026DCABE50C2214818ABC2523FBD091CE10`):
  **6/6 KILLED، 6/6 استعادة بايت-مطابقة** (`restore_ok=true`)، `--verify-only` 6/6؛
  التقرير `target/mutation_gate/b30-report.json`.
- **السلسلة الكاملة (من أسطر `test result:` فقط):**
  - debug: **333 سطر نتيجة، 5131 ناجحًا، 0 فاشل، 51 متجاهلًا** (rc=0، 2376.3s)،
    السجل `%TEMP%\opencode\sh30\full_chain_debug_b30.log`.
  - release: **333 سطر نتيجة، 5126 ناجحًا، 0 فاشل، 51 متجاهلًا** (rc=0، 7030.8s)،
    السجل `%TEMP%\opencode\sh30\full_chain_release_b30.log`.
  - الاختبارات الحسّاسة كلها خضراء في الوضعين (منها `ao_g2_diag_diff_10_rows`،
    `m5_diagnostic_surface_baseline`، `stdlib_*`، `ownership_signature_axis`،
    `e10_collection_contracts`، `p2_s1..s4`، `b26` C03/C04، `b27`، `b28`،
    `e30003_diagnostic_cells`، `ownership_adversarial`، `tooling_agreement`،
    `phase4_ownership_display`، `ownership_security_master`، `p4_s1_lsp_contract_controls`).
  - ملاحظة شفافية: المحاولة الأولى لسلسلة debug (06:37) أُجهضت أثناء الترجمة حين
    أُنهيت عمليات وكلاء آخرين متزامنين (قُتل `rustc` الخاص بـ
    `e19_option_result_contract`)؛ أُعيد التشغيل بعد إيقاف الوكيلين الآخرين
    فاكتملت السلسلتان بلا أي فشل. لا تغيير كود ولا تخفيف عتبة.
- **التجميد:** `%TEMP%\shahin_snap_live24_20261229` +
  `%TEMP%\snap_live24_hashes_20261229.txt` (**613/613** ملف `.rs`،
  `expected=613 snapshot=613 live=613`، `diff_count=0`، **`VERIFY_OK`**).

## الحدود غير المغلقة (بلا تخفيف)

- `E-USE-AFTER-PARTIAL-MOVE` يبقى لـ`UseAfterPartialMove` (بند D-8 المفتوح).
- `E-OWNERSHIP` يبقى للرسائل غير المعروفة، وwhole-struct بعد نقل حقل، ورفض
  dangling-return على Arena.
- `--check --json` schema v1 بلا تغيير؛ `message_key` غير مُصدَّر على السلك.
- **P4 غير مغلقة** (S5 مغلقة؛ يتبقى E2E اليدوي داخل Tauri وتوسيع سطح LSP)؛
  **P5 لم تبدأ**.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` لم تُرفع:** عولج الشرط 3
  من `P0_GATE_DECISION_B28.md` §5؛ الشروط 1 (المراجعة الأمنية المستقلة)، 2
  (الاختبار الخصومي + fuzzing) و4 (البناء الموقّع/المتكرر) ما زالت مفتوحة.

## الأدلة

- `docs/compiler/RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`
- `docs/compiler/AO-B30-CONSUMPTION-DIAG-UNIFICATION-PREREG-01.md`
- `tests/b30_consumption_diag_unification_controls.rs`
- `tools/mutations/b30-consumption-diag-unification-2026-12-29.json`
- `SECURITY_MODEL.md`، `BOUNDARIES_E1_E2_B29.md` (E2.5)،
  `P0_GATE_DECISION_B28.md` (§7)، `TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`،
  `docs/compiler/STATUS.md`

## Git

كل تعديلات الشريحة غير ملتزمة؛ لا `commit` ولا `push` بدون إذن صريح منفصل لكلٍّ منهما.
