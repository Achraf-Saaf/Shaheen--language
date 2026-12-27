# MILESTONE — P3/F2: تجريد OS — خيوط حقيقية وشبكة وخادم HTTP تحت حمل

**التاريخ:** 2026-12-26 · **الحالة:** مغلقة قياسًا في debug وrelease على المسارين (Legacy وArena)
مع فجوة سابقة لنا مقيسة ومعلنة (`m5_diagnostic_surface_baseline`) ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمر**

## ما أُغلق

| البند | الحالة | الدليل |
|---|---|---|
| التسجيل المسبق المجمّد قبل أي تعديل إنتاجي | مُغلق | `docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md` — SHA-256 `DAF49FFFC2677FA345BEFF2DD32E5EFD0D4B746710629F53F30407CCC2AB738F` |
| `خيط_شغّل(closure مباشر بلا captures، معامل عددي) -> عدد` على المسارين | مُغلق | الضوابط 1، 5، 6، 7، 11؛ الطفرتان 2 و5 |
| `خيط_انتظر(مقبض) -> عدد` (`0` نجاح؛ `-1` لمقبض غير صالح/مكرر بلا UAF) | مُغلق | الضابطان 2 و6؛ الطفرة 3 |
| رفض fail-closed للأشكال غير المقبولة (captures، closure مخزّن، arity، نوع غير عددي، وليس closure) | مُغلق | الضابطان 3 و4؛ الطفرتان 4 و6 |
| خيوط OS حقيقية عبر `CreateThread`/`pthread_create` + join (`WaitForSingleObject`/`pthread_join`) | مُغلق | الضابطان 6 (عدّاد mutex 200000 عبر 8 خيوط) و7 (300 spawn/join متتابع) |
| IR: `declare i64 @shahin_thread_spawn(i8*, i64)` و`declare i64 @shahin_thread_join(i64)` ومعامل closure كـfunction pointer لا global string | مُغلق | الضابط 10؛ الطفرة 5 |
| إصلاح G3: `listen(s, 16)` → `listen(s, 128)` | مُغلق | الضابط 9 (32/32 اتصال معلق بعد أن كان الأساس 16/32 `WSAECONNREFUSED`)؛ الطفرة 1 |
| **بوابة الخروج: خادم HTTP/1.1 صغير تحت 32 عميلًا متزامنًا بخيوط حقيقية** | **مُغلق** | الضابط 8 (كل العملاء `HTTP/1.1 200 OK` وجسم `HELLO`، joins الخادم `0`، خروج `0` بلا أخطاء) على المسارين |
| فصل معاملات الخيوط (8 قيم مميزة بلا تداخل) | مُغلق | الضابط 11 |
| عدم تأثر سطح الشبكة/القفل/القناة/`خيط_اختبار_تزامن` القائم | مُغلق | الضابط 12 |
| حساسية الضوابط | 6/6 طفرات كاسرة ومستعادة بايت-مطابق | `tools/mutations/p3-f2-os-threads-net-2026-12-26.json`؛ `--verify-only` 6/6؛ `report.json` |
| ضوابط F2 debug | خضراء | 12/12 (`test result: ok. 12 passed; ... 58.07s`، `%TEMP%\p3f2_ctrl_debug.log`) |
| ضوابط F2 release | خضراء | 12/12 (`test result: ok. 12 passed; ... 16.32s`، `%TEMP%\p3f2_ctrl_release.log`) |
| السلسلة الكاملة debug | 5073 ناجحًا، 3 فاشل، 51 متجاهَلًا | 327 سطر `test result:`، 320 هدفًا (`%TEMP%\full_chain_debug_p3_f2.log`)؛ الفشل الثلاثي هو فجوة `m5` السابقة فقط |
| السلسلة الكاملة release | 5066 ناجحًا، 5 فاشل، 51 متجاهَلًا | 327 سطر `test result:`، 320 هدفًا (`%TEMP%\full_chain_release_p3_f2.log`، قياس تاريخي)؛ الفشل: 2 `cli_drop_loss_injection` (كانا في release فقط وقتها؛ أُزيل حصر debug في 2026-12-27) + 3 فجوة `m5` السابقة (أُصلحت المتوقعات المقيسة)؛ **لا فشل F2**؛ السلسلة الأخيرة 5101/0/51 |
| التجميد | 589/589 ملف `.rs`، `diff_count=0` | `%TEMP%\shahin_snap_live17_20261226` + `%TEMP%\snap_live17_hashes.txt`؛ `verify`: `expected=589 snapshot=589 live=589` |

## الفجوة المقيسة السابقة لـF2

- `m5_diagnostic_surface_baseline` يفشل في 3 اختبارات (2 ناجح، 3 فاشل) لأن Legacy يعطي
  `compiler/lexer.sha` **34 صفًا/8 حقول** بدل المتوقع **56/30**. ثبتت عند `ef7e39a4`
  النظيف وبـBisect (`9c60ab61`/`d0062171`/`ee0496d6` = 56/30 ثم `e60c0afa` = 34/8)؛
  السبب التزام الآخر `e60c0afa` وليس F2. لم تُصلح ولم تُخفَّف عتبتها ولم يُعدَّل عمل الآخرين.
- الاختبارات الحساسة التسع الأخرى خضراء في debug وrelease: `ao_g2_diag_diff_10_rows` 2/2،
  `stdlib_unsupported_boundary` 7/7، `stdlib_authority_axis` 6/6،
  `ownership_signature_axis` 9/9، `e10_collection_contracts` 9/9،
  `p2_s1_collections_controls` 28/28، `p2_s2_text_controls` 14/14،
  `p2_s3_files_os_controls` 14/14، `p2_s4_json_pkg_controls` 14/14.

## القياس

- **الضوابط:** `tests/p3_f2_os_threads_net_controls.rs` — SHA-256
  `4EB99F29B3FC0076AA602123872EAD494F99C7144891DA611814A2BF499AF08B` — **12/12** debug
  و**12/12** release؛ تشغّل كل برنامج على Legacy و`--arena` وتتحقق من exit/stdout/stderr
  ووجود/غياب `output.exe` ومن IR حيث يلزم، ولا تسمح بـ`MEMORY LEAK DETECTED`.
- **الطفرات:** `tools/mutations/p3-f2-os-threads-net-2026-12-26.json` — SHA-256
  `EAB22CB15FF4B455989C27960E6678DA3CFB2DD9C45704993675DAFFD7445902` — **killed 6/6،
  restored 6/6** بايت-مطابق (SHA-256 قبل==بعد): `p3f2-backlog-16` (control 9)،
  `p3f2-thread-trampoline-drops-arg` (control 1)،
  `p3f2-join-invalid-handle-returns-zero` (control 2)،
  `p3f2-spawn-accepts-capturing-closure` (control 3)،
  `p3f2-spawn-not-function-pointer` (control 10)،
  `p3f2-spawn-legacy-shape-check-dropped` (control 4).
- **السلسلة debug:** `cargo test --offline --no-fail-fast -j 2` — 327 سطر `test result:`،
  **5073 ناجحًا، 3 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p3_f2.log`)؛ ضوابط F2
  **12/12**، والاختبارات المجاورة F1 12/12 وF4 Rust 12/12 وF4 Python 13/13 خضراء؛
  الفشل الثلاثي هو `m5` السابقة فقط.
- **السلسلة release:** `cargo test --release --offline --no-fail-fast -j 6` — 327 سطر
  `test result:`، **5066 ناجحًا، 5 فاشل، 51 متجاهَلًا**
  (`%TEMP%\full_chain_release_p3_f2.log`)؛ ضوابط F2 **12/12** والمجاورة كلها خضراء؛
  الفشل = 2 `cli_drop_loss_injection` (كانا في release فقط وقتها؛ أُزيل حصر debug
  في 2026-12-27 فأصبحا يمرّان في debug وrelease) + 3 `m5` السابقة (أُصلحت المتوقعات المقيسة).
- **التجميد:** `%TEMP%\shahin_snap_live17_20261226` + `%TEMP%\snap_live17_hashes.txt` —
  **589/589** ملف `.rs`؛ `verify`: `expected=589 snapshot=589 live=589`، `diff_count=0`
  (اختير `live17` لتفادي اسم `live16` المذكور في ملاحظات F4 المتزامنة).
- **الملفات الإنتاجية المعدَّلة من هذا العمل:** `src/ast_to_mir.rs`،
  `src/builtin_registry.rs`، `src/mir_to_ir.rs`، `src/qamar/runtime.c`،
  `src/semantic/mod.rs`، `src/semantic_arena.rs`؛ وضوابط/كتالوج الطفرات؛ ووثائق
  `RESULTS`/`MILESTONE`/`STATUS`/`TODO`/`MASTER`.

## الحدود (مقيسة، لا مُخفَّفة)

- شكل العامل فقط: معامل عددي واحد + closure مباشر بلا captures بمعامل واحد؛ الرفض
  fail-closed للـcaptures/closure المخزّن/تعدد أو صفر المعاملات/الأنواع غير العددية/غير
  الـclosure؛ لا تمرير بيئة captures.
- لا detach/cancel/نتيجة عامل/TLS/أولوية/condition variable/rwlock؛ قيمة إرجاع العامل
  تُتجاهل؛ يجب join صريح عبر `خيط_انتظر`؛ مقبض غير مُنضم قد يبقى حتى خروج العملية.
- جدول خيوط ثابت bounded بسعة 1024 ووسوم generation؛ النفاد يعيد `0` من `خيط_شغّل`،
  وjoin غير الصالح/المكرر يعيد `-1`.
- `listen(s, 128)` سعة رأس ثابتة للبوابة المقيسة (32) وليست طابورًا غير محدود؛ حدود OS/SYN
  قد تنطبق خلفها.
- فروق المسارين الموروثة (Legacy captures/تحكم داخلي مقابل Arena) لم تُوسَّع ولم تُخفَ؛
  عمال captures مرفوضون fail-closed على المسارين والضوابط تستخدم أجسامًا مستقيمة.
- المقاييس على ويندوز (Winsock2/`CreateThread`)؛ فرع POSIX منفَّذ في `runtime.c` لكن غير
  مقيس على لينكس (Linux support unverified).
- `m5_diagnostic_surface_baseline` فجوة سابقة مقيسة (2 ناجح/3 فاشل، 34/8 مقابل 56/30)؛
  لم تُصلح ولم تُخفَّف في هذه الشريحة.
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة؛ F2 وحدها ليست إغلاق P3.

## الملفات

- `docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md` (التسجيل المسبق المجمّد)
- `docs/compiler/RESULTS_P3_F2_OS_THREADS_NET.md`
- `tools/mutations/p3-f2-os-threads-net-2026-12-26.json`
- `tests/p3_f2_os_threads_net_controls.rs`
- `src/ast_to_mir.rs`، `src/builtin_registry.rs`، `src/mir_to_ir.rs`، `src/qamar/runtime.c`،
  `src/semantic/mod.rs`، `src/semantic_arena.rs`
- `docs/compiler/STATUS.md`، `TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`
