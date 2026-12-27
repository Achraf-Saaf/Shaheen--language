# MILESTONE — P3/F1: عقد `خارجي` C-bound وربط مكتبة C حقيقية (SQLite)

**التاريخ:** 2026-12-25 · **الحالة:** مغلقة قياسًا في debug وrelease مع فجوة سابقة لنا مقيسة
ومعلنة (`m5_diagnostic_surface_baseline`) · **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| صيغة `خارجي "<رمز C>"` والتحقق الصارم من الرمز | مُغلق | الضوابط 1، 2، 4؛ الطفرتان 1 و9 |
| جدول ABI المغلق fail-closed (scalar/pointer/void) على المسارين | مُغلق | الضابطان 1 و3؛ الطفرة 5 |
| خريطة رمز C الدقيق في Legacy وArena (بلا `w_`/sanitizer) | مُغلق | الضابطان 1 و11؛ الطفرتان 2 و3 |
| `declare` لكل رمز C مستخدم + dedupe/رفض التعارض + بلا تحذير ربط كاذب | مُغلق | الضابط 1؛ الطفرة 4 |
| C-bound يبقى `UnsafeFunction` وفحص العدد/الأنواع | مُغلق | الضابط 5 |
| تحويلات ABI الصريحة (`trunc`/`zext`) و`call void`/`i32`/`double`/`i8*` | مُغلق | الضابطان 1 و6؛ الطفرة 7 |
| إصلاح G4 `%%N`→`%N` في قوالب إرجاع `عدد32`/`Int32` | مُغلق (`da5cdaab`) | الضابط 6 وتحققه من IR و`p3_g4_i32_return_cast` 9/9 |
| `--link-lib`/`--link-dir` متكرران + رفض fail-closed برمز خروج 2 | مُغلق | الضابطان 8 و9؛ الطفرة 6 |
| ملف صريح مطلق/نسبي مقابل اسم بسيط `-l<name>` + `-L<abs>` مع بقاء `-static` | مُغلق | الضابط 9؛ الطفرة 6 |
| تمرير خيارات الربط عبر `--pkg build|test` إلى الابن مع `--arena` | مُغلق | الضابط 10؛ الطفرة 8 |
| **بوابة الخروج: SQLite حقيقي على ويندوز (`winsqlite3.dll`)** | **مُغلق** | الضابط 2 (import library مولَّد مؤقتًا + فتح/إنشاء/إدراج/قراءة `42`/إغلاق بلا تسريب) |
| رمز C غائب يفشل عند الرابط fail-closed | مُغلق | الضابط 7 |
| `خارجي` العادي وstdlib/pipeline القديم بلا أثر | مُغلق | الضابط 11 + الاختبارات الحساسة المجاورة |
| ملكية المؤشرات عند حد C بلا تسريب/تحرير مزدوج | مُغلق | الضابط 12 |
| حساسية الضوابط | 9/9 طفرات كاسرة ومستعادة بايت-مطابق | `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json` |
| ضوابط F1 debug | خضراء | 12/12 (`%TEMP%\f1_ctrl_debug_full.txt`) |
| ضوابط F1 release | خضراء | 12/12 (`%TEMP%\f1_ctrl_release_full.txt`) |
| السلسلة الكاملة debug | 5036 ناجحًا، 3 فاشل، 51 متجاهَلًا | 324 سطر `test result:`؛ الفشل الثلاثي هو فجوة `m5` السابقة |
| السلسلة الكاملة release | 5030 ناجحًا، 16 فاشلًا، 51 متجاهَلًا | 325 سطر `test result:` (قياس تاريخي)؛ الفشل: 2 `cli_drop_loss_injection` (كانا في release فقط وقتها؛ أُزيل حصر debug في 2026-12-27) + 3 فجوة `m5` السابقة (أُصلحت المتوقعات المقيسة 2026-12-27) + 11 لهدف F4 المتزامن (`dll not produced` بسبب `CARGO_TARGET_DIR` الوراثي)؛ **لا فشل F1** |
| التجميد | 587/587 ملف `.rs`، `diff_count=0` | `%TEMP%\shahin_snap_live14_20261225` + `%TEMP%\snap_live14_hashes.txt`؛ `verify`: expected=587 snapshot=587 live=587 |

## الفجوة المقيسة السابقة لـF1

- `m5_diagnostic_surface_baseline` يفشل في 3 اختبارات (2 ناجح، 3 فاشل) لأن Legacy يعطي
  `compiler/lexer.sha` **34 صفًا/8 حقول** بدل المتوقع **56/30**.
- ثبت في worktree نظيف عند `ef7e39a4` (بلا تعديلات F1)؛ وBisect: `9c60ab61`/`d0062171`/
  `ee0496d6` = 56/30، ثم `e60c0afa` = 34/8 (ومنه `f7ef2d61` و`ef7e39a4` = 34/8).
  السبب التزام الآخر `e60c0afa` في فحص إسناد النوع، وليس عمل F1.
- القرار: تسجيل الفجوة بقياسها دون تعديل عمل الآخرين أو تخفيف عتبة `m5`؛ الاختبارات
  الحساسة التسع الأخرى خضراء في debug (وترد في قياس release أدناه).

## القياس

- **الضوابط:** `tests/p3_f1_extern_c_abi_controls.rs` — **12/12** debug و**12/12**
  release؛ تستعمل `env!("CARGO_BIN_EXE_shahin")` في البروفايل الجاري، وتشغّل البرامج
  على Legacy و`--arena` وتقارن stdout/exit ولا تسمح بـ`MEMORY LEAK DETECTED`.
- **الطفرات:** 9/9 killed و9/9 restored بايت-مطابق (SHA-256 قبل==بعد)؛ `--verify-only`
  9/9 مراسٍ سليمة؛ التقرير `target/mutation_gate/report.json`.
- **السلسلة debug:** `cargo test --offline --no-fail-fast -j 2` — 324 سطر
  `test result:`، **5036 ناجحًا، 3 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_debug_p3_f1_c.log`).
- **السلسلة release:** `cargo test --release --offline --no-fail-fast -j 6` مع
  `CARGO_TARGET_DIR=%TEMP%\shahin_release_check` — **325 سطرًا، 5030 ناجحًا، 16 فاشلًا،
  51 متجاهَلًا** (`%TEMP%\full_chain_release_p3_f1.log`)؛ ضوابط F1 **12/12** والمرافقة
  كلها خضراء؛ الفشل الـ16 = 2 `cli_drop_loss_injection` (كانا في release فقط وقتها؛
  أُزيل حصر debug في 2026-12-27) + 3 فجوة `m5` السابقة (أُصلحت المتوقعات المقيسة) +
  11 لهدف `p3_f4_rust_cdylib_controls` المتزامن (`dll not produced for f4rust`
  لأن `cargo build` الداخلي يرث `CARGO_TARGET_DIR` فيُخرج `f4rust.dll` إلى
  `%TEMP%\shahin_release_check\release\f4rust.dll`؛ متحقق)، بلا أي فشل في اختبارات F1.
- **التجميد:** `%TEMP%\shahin_snap_live14_20261225` + `%TEMP%\snap_live14_hashes.txt` —
  **587/587** ملف `.rs`؛ `verify`: `expected=587 snapshot=587 live=587`، `diff_count=0`.
- **الملفات الإنتاجية المعدَّلة من هذا العمل:** `src/main.rs`، `src/mir_to_ir.rs`،
  `src/semantic/mod.rs`، `src/semantic_arena.rs`؛ وضوابط/كتالوج الطفرات؛ ووثائق
  `RESULTS`/`MILESTONE`/`STATUS`/`TODO`/`MASTER`.
- **الاختبارات المرافقة الخضراء:** `p3_f1_parser_extern_c_abi` 5/5،
  `p3_f1_semantic_extern_c_abi` 4/4، `p3_f1_lowering_extern_c_abi` 2/2،
  `p3_f1_cli_link_options` 6/6، `p3_f1_builtin_pointer_return` 3/3،
  `p3_g4_i32_return_cast` 9/9، `p3_integer_width_audit_controls` 9/9،
  `stdlib_unsupported_boundary` 7/7، `stdlib_authority_axis` 6/6،
  `ownership_signature_axis` 9/9، `e10_collection_contracts` 9/9،
  `p2_s1_collections_controls` 28/28، `p2_s2_text_controls` 14/14،
  `p2_s3_files_os_controls` 14/14، `p2_s4_json_pkg_controls` 14/14،
  `ao_g2_diag_diff_10_rows` 2/2.

## الحدود (مقيسة، لا مُخفَّفة)

- سطح ABI المغلق: `i64`/`i32`/`double`/`i8*`/`void` فقط؛ لا `f32`، bool، char، byte،
  بنى/مصفوفات بالقيمة، مراجع، generics، variadics، callbacks، ولا اصطلاح نداء غير
  الافتراضي؛ غير المدعوم مرفوض fail-closed.
- لا تحليل ترويسات C ولا اكتشاف مكتبات ولا autolink لتبعيات `shahin.toml`؛ المستخدم
  يزوّد رمز C الدقيق و`--link-lib`/`--link-dir` (وWindows import library تُولَّد في
  الاختبار بـ`gendef`/`dlltool`).
- الملكية عند حد C مسؤولية صريحة للمبرمج: `مؤشر` غير مالكة، تحرير كائنات C عبر API
  الخاص بها (`sqlite3_finalize`/`sqlite3_close`)، ولا finalizer/GC.
- `خارجي` العادي يحتفظ بالربط القديم؛ لا تغيير في prelude أو `stdlib_authority`.
- منصة SQLite المقيسة: `winsqlite3.dll` الحقيقي على ويندوز (المسار غير الويندوزي في
  الضابط مكتبة C خارجية بالعقد نفسه)؛ لا تبعية SQLite/شبكة للمترجم أو البناء.
- موضع خيارات `--pkg` بعد `--pkg build|test`؛ القيم المبدوءة بـ`-` مرفوضة.
- `m5_diagnostic_surface_baseline` فجوة سابقة مقيسة (34/8 مقابل 56/30) سببها `e60c0afa`؛
  لم تُصلح ولم تُخفَّف عتبتها في هذه الشريحة.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة؛ F1 وحدها ليست إغلاق P3.

## الملفات

- `docs/compiler/AO-P3-F1-EXTERN-C-ABI-PREREG-01.md` (التسجيل المسبق المجمّد)
- `docs/compiler/RESULTS_P3_F1_EXTERN_C_ABI.md`
- `tools/mutations/p3-f1-extern-c-abi-2026-12-24.json`
- `tests/p3_f1_extern_c_abi_controls.rs` واختبارات F1/G4 المرافقة
- `src/main.rs`، `src/mir_to_ir.rs`، `src/semantic/mod.rs`، `src/semantic_arena.rs`
  (بالإضافة إلى ملفات الربط/الخفض في التزامات سابقة/متزامنة يغطيها القياس)
- `docs/compiler/STATUS.md`، `TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`
