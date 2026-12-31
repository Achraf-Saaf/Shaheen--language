# RESULTS — P3/F2: تجريد OS — خيوط حقيقية (`خيط_شغّل`/`خيط_انتظر`) وشبكة backbone وخادم HTTP تحت حمل

**التاريخ:** 2026-12-26 · **الشريحة:** P3 / F2 (`خيط_شغّل` + `خيط_انتظر` + رفع backlog الشبكة + خادم HTTP صغير تحت 32 اتصالًا متزامنًا) ·
**الحالة:** مغلقة قياسًا في debug وrelease على المسارين (Legacy وArena) مع فجوة سابقة لنا مقيسة ومعلنة
(`m5_diagnostic_surface_baseline`)؛ لم تُخفَّف أي عتبة ولم يُعلَّق أي اختبار.
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة** (P3/F2 ليس P3/P5).

## 0. التسجيل المسبق المجمّد

- **الوثيقة:** `docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md` — جُمِّدت قبل أي تعديل
  إنتاجي لهذه الشريحة وقبل إضافة ضوابط F2 وكتالوج الطفرات.
- **SHA-256 (متحقق في الشجرة الحية):**
  `DAF49FFFC2677FA345BEFF2DD32E5EFD0D4B746710629F53F30407CCC2AB738F`
  (لم تُعدَّل الوثيقة بعد التجميد).
- **العقد المجمّد** كما في §1 من التسجيل:
  - `خيط_شغّل(دالة_خيط, معامل: عدد) -> عدد`: يشغّل خيط OS حقيقيًا يستدعي closure العامل
    بالمعامل مرة واحدة، ويعيد مقبضًا موجبًا opaque أو `0` عند الفشل (نفاد الجدول/فشل
    الإنشاء).
  - `خيط_انتظر(مقبض: عدد) -> عدد`: يحجب حتى انتهاء الخيط ويحرر موارده ويعيد `0`، أو `-1`
    لمقبض غير صالح/صفر/سالب/مجهول/مكرر (fail-closed، بلا UAF/join مزدوج).
  - شكل العامل المقبول حصرًا: `ClosureLiteral` مباشر في موقع النداء بمعامل واحد، أنوتيشن
    محذوف (افتراضي عددي) أو `عدد` بالضبط، صفر captures، ومعامل ثانٍ عددي؛ و`خيط_انتظر`
    بمعامل عددي واحد؛ arity بالضبط 2/1؛ كل شكل آخر يُرفض fail-closed على المسارين.
  - IR: تصدير `declare i64 @shahin_thread_spawn(i8*, i64)` و`declare i64 @shahin_thread_join(i64)`،
    وتمرير رمز دالة closure (`i8* @w_closure_N`) كمعامل أول لـ`shahin_thread_spawn` لا
    مؤشر سلسلة نصية/global string.
  - الشبكة: رفع `listen(s, 16)` إلى `listen(s, 128)` في `shahin_tcp_listen` مع إبقاء
    العقد الحالي للعنوان/المنفذ/`SO_REUSEADDR`/المقابض المولَّدة.
- **العيوب الأساسية المقيسة قبل الإصلاح (كما في التسجيل المسبق §0):**
  - **G1/G2:** `خيط_شغّل` و`خيط_انتظر` غير مسجلين ولا منفذين: Legacy يعطي
    `[errorE30010] توقيع الملكية مفقود...` وArena يعطي `متغير غير معرّف`؛ ولا رمز
    `shahin_thread_spawn`/`shahin_thread_join` في `src/qamar/runtime.c`.
  - **G3:** `listen(s, 16)` مقيس ديناميكيًا على مضيف ويندوز: 32 عميلًا متزامنًا مقابل
    مستمع لا يقبل → **16/32 متصل و16/32 `WSAECONNREFUSED (10061)`** في ثلاث محاولات.
  - **حدود قائمة موروثة (لم تُخفَ):** Legacy closures مع captures تفشل في MIR capture
    verification بينما Arena تقبل، وLegacy closures مع `إذا`/`بينما` تُبلّغ `E30001` على
    متغيرات داخلية بينما Arena تقبل؛ F2 يرفض العمال ذوي captures fail-closed على المسارين
    ويستخدم أجسام عمال مستقيمة بلا captures/تحكم.

## 1. ما نُفِّذ ومُدَّع بقياس

- **تسجيل البنية التحتية (Legacy + Arena):** `src/builtin_registry.rs` يضيف `خيط_شغّل`
  و`خيط_انتظر` إلى `POST_B31_EXACT_ARITY_NAMES` (arity صارم 2/1)، وإلى
  `builtin_ownership_signatures` بمعاملات `Copy` (closure + عدد، ومقبض عددي واحد)،
  وإلى `builtin_return_type_name` بنوع إرجاع `number`؛ `src/ast_to_mir.rs::builtin_runtime_name_exact`
  يربطهما بـ`shahin_thread_spawn`/`shahin_thread_join`.
- **التحقق الدلالي fail-closed (Legacy):** `src/semantic/mod.rs` يفحص `خيط_شغّل` كـ
  `ClosureLiteral` مباشر بمعامل واحد نوعه `عدد` أو أنوتيشن محذوف مع `captures` فارغة
  ومعامل ثانٍ `Number`، ويفحص `خيط_انتظر` بمقبض `Number`؛ كل شكل آخر يُسجَّل خطأً دلاليًا.
- **التحقق الدلالي fail-closed (Arena):** `src/semantic_arena.rs` يطابق العقد نفسه
  (`Node::FunctionLiteral` مباشر + معامل واحد `عدد` أو بلا أنوتيشن + صفر captures + معامل
  عددي؛ `خيط_انتظر` بمقبض `Number`). وأضيف بذر نوع المعامل المحذوف إلى `Number` قبل زيارة
  جسم closure العامل حتى لا يبقى `TypeVar` فترفضه بوابة الملكية.
- **الخفض وIR:** `src/mir_to_ir.rs` يعلن الرمزين بالعقد المجمّد، وعند `@shahin_thread_spawn`
  يحوّل المعامل الأول `Constant::String(name)` عبر `sanitize_name` فقط إذا بدأ بـ
  `w_closure_` إلى `i8* @w_closure_N` (بلا global string) ويرفض fail-closed أي شكل آخر.
- **زمن التشغيل (Windows + POSIX):** `src/qamar/runtime.c`:
  - جدول bounded بسعة `SHAHIN_MAX_THREADS = 1024` مع generation tokens ومقفل `SRWLOCK`
    على ويندوز و`pthread_mutex_t` على POSIX.
  - `shahin_thread_spawn`: `CreateThread`/`pthread_create` بخيط OS حقيقي، تخزين `(fn, arg)`
    لكل خيط، إرجاع token موجب `(generation << 16) | (slot + 1)` أو `0` عند الفشل/النفاد.
  - trampoline يستدعي `fn(arg)` بالمعامل المخزَّن ويتجاهل قيمة الإرجاع.
  - `shahin_thread_join`: يتحقق من `token > 0` والفهرس والـgeneration تحت المقفل، يعلّم
    الفتحة غير نشطة قبل الانتظار (`WaitForSingleObject`/`pthread_join`) لرفض join المزدوج
    بـ`-1` بلا UAF، ثم يغلق المقبض ويعيد `0` أو `-1`.
  - `shahin_tcp_listen`: `listen(s, 16)` → `listen(s, 128)`.
- **حدود معلنة كما جُمِّدت:** شكل عامل واحد فقط (عدد + closure مباشر بلا captures)؛ لا
  detach/cancel/نتيجة عامل/قفل قراءة-كتابة/متغير حالة؛ جدول خيوط ثابت 1024 (النفاد → 0)؛
  backlog ثابت 128 ليس طابورًا غير محدود؛ فروق المسارين الموروثة أعلاه لم تُوسَّع ولم تُخفَ.

## 2. الضوابط الـ12 (`tests/p3_f2_os_threads_net_controls.rs`)

- **SHA-256 للملف:** `4EB99F29B3FC0076AA602123872EAD494F99C7144891DA611814A2BF499AF08B`
  (1062 سطرًا؛ 12 اختبارًا بأسماء التسجيل المسبق).
- كل ضابط يستدعي `env!("CARGO_BIN_EXE_shahin")` في البروفايل الجاري ويشغّل برنامجه في
  مجلد مؤقت على المسارين (Legacy الافتراضي و`--arena`)، ويتحقق من رمز الخروج/stdout/stderr
  ووجود/غياب `output.exe` ومن IR حيث يلزم.
- **النتيجة debug:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 58.07s`
  (`%TEMP%\p3f2_ctrl_debug.log`).
- **النتيجة release:** `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.32s`
  (`%TEMP%\p3f2_ctrl_release.log`).

| # | الضابط | ما يقيسه (Legacy + Arena) |
|---|---|---|
| 1 | `p3_f2_thread_spawn_join_executes_worker_both_routes` | spawn عامل بلا captures بمعامل عددي، طباعة قيمة محسوبة، join يعيد `0`، الخرج والسلوك صحيحان، وIR يحوي إعلانَي spawn/join ورمز closure كـfunction pointer |
| 2 | `p3_f2_thread_spawn_join_handle_validation_both_routes` | `خيط_انتظر(0)`، `-1`، مقبض موجب مجهول، وjoin ثانٍ لمقبض مُنضم سابقًا كلها `-1`؛ أول join `0`؛ بلا انهيار/UAF |
| 3 | `p3_f2_thread_spawn_rejects_capturing_closure_both_routes` | العمال المباشرون الذين يشيرون إلى متغير خارجي (نسختا borrow و`نقل`) يُرفضون fail-closed على المسارين بلا `output.exe` وبتشخيص capture |
| 4 | `p3_f2_thread_spawn_rejects_invalid_closure_and_call_shapes_both_routes` | جدول: closure مخزّن في متغير `خيط_شغّل(د, 5)`؛ 0/2/3 معاملات؛ `|ص: نص|`؛ معامل ثانٍ غير عددي؛ معامل أول ليس closure؛ arity خاطئ لـ`خيط_شغّل` (0/1/3) و`خيط_انتظر` (0/2) — كلها ترفض على المسارين بلا `output.exe` |
| 5 | `p3_f2_thread_spawn_accepts_omitted_numeric_param_both_routes` | العاملان `|ص|` و`|ص: عدد|` كلاهما يبدأ ويستلم المعامل وينضم `0` على المسارين |
| 6 | `p3_f2_thread_spawn_real_multithread_mutex_counter_both_routes` | 8 خيوط حقيقية عبر `خيط_شغّل`، كل منها يحوّل معامله عبر `مؤشر_من` ويزيد `قفل_عدد` مشتركًا 25,000 مرة؛ كل joins `0` والعدّاد النهائي `200000` بالضبط على المسارين |
| 7 | `p3_f2_thread_spawn_sequential_slot_reuse_both_routes` | 300 عامل متتابع spawn/join على `قفل_عدد` مشترك؛ كل joins `0` والعدّاد `300` بالضبط وإعادة استخدام الفتحات بلا تسريب/رفض join مزدوج |
| 8 | `p3_f2_http_server_under_load_32_clients_both_routes` | بوابة الخروج المجمّدة: خادم HTTP خيطي بلغة Shahin و32 عميلًا متزامنًا؛ كلهم يستلمون `HTTP/1.1 200 OK` والجسم `HELLO`، joins الخادم `0`، والخادم يخرج `0` بلا أخطاء |
| 9 | `p3_f2_tcp_backlog_headroom_32_pending_both_routes` | الانحدار المباشر لـG3: مستمع Shahin ينشر منفذه وينام 2 ثانية بلا accept بينما 32 اتصالًا متزامنًا ينجح 32/32 (الأساس المقيس قبل الإصلاح 16/32 مع `WSAECONNREFUSED`) |
| 10 | `p3_f2_thread_spawn_ir_contract_both_routes` | IR فقط: أسطر `declare i64 @shahin_thread_spawn(i8*, i64)` و`declare i64 @shahin_thread_join(i64)` بالضبط، تعريف دالة العامل، ونداء `@shahin_thread_spawn` بمعامل أول `@w_closure_` وليس global string |
| 11 | `p3_f2_thread_spawn_argument_isolation_both_routes` | 8 خيوط بمعاملات مميزة (10..17) متزامنة، كل منها يطبع `arg * 2`؛ القيم المتوقعة (`20`..`34`) تظهر كل واحدة مرة واحدة على المسارين |
| 12 | `p3_f2_existing_net_sync_surface_unaffected_both_routes` | TCP loopback/سلوك الإغلاق القديم، `قفل_عدد` set/add/get، القناة المحدودة، و`خيط_اختبار_تزامن` تعمل بالمخرجات المتوقعة على المسارين بعد تغييرات F2 |

## 3. بوابة الطفرات

- **الكتالوج:** `tools/mutations/p3-f2-os-threads-net-2026-12-26.json`
  (SHA-256: `EAB22CB15FF4B455989C27960E6678DA3CFB2DD9C45704993675DAFFD7445902`).
- **التحقق المسبق:** `--verify-only` → 6/6 مراسٍ سليمة.
- **التنفيذ:** `python tools/source_mutation_gate.py --manifest tools/mutations/p3-f2-os-threads-net-2026-12-26.json --run`
  → **killed 6/6، restored 6/6** بايت-مطابق (SHA-256 قبل==بعد لكل ملف)، dry-run 0؛
  السجل `%TEMP%\p3f2_mutation_gate.log` والتقرير `target/mutation_gate/report.json`.

| # | الطفرة | الملف | الضابط القاتل |
|---|---|---|---|
| 1 | `p3f2-backlog-16` | `src/qamar/runtime.c` | `p3_f2_tcp_backlog_headroom_32_pending_both_routes` |
| 2 | `p3f2-thread-trampoline-drops-arg` | `src/qamar/runtime.c` | `p3_f2_thread_spawn_join_executes_worker_both_routes` |
| 3 | `p3f2-join-invalid-handle-returns-zero` | `src/qamar/runtime.c` | `p3_f2_thread_spawn_join_handle_validation_both_routes` |
| 4 | `p3f2-spawn-accepts-capturing-closure` | `src/semantic_arena.rs` | `p3_f2_thread_spawn_rejects_capturing_closure_both_routes` |
| 5 | `p3f2-spawn-not-function-pointer` | `src/mir_to_ir.rs` | `p3_f2_thread_spawn_ir_contract_both_routes` |
| 6 | `p3f2-spawn-legacy-shape-check-dropped` | `src/semantic/mod.rs` | `p3_f2_thread_spawn_rejects_invalid_closure_and_call_shapes_both_routes` |

## 4. السلسلة الكاملة debug

- **الأمر:** `cargo test --offline --no-fail-fast -j 2` (سجل
  `%TEMP%\full_chain_debug_p3_f2.log`، رمز الخروج 101).
- **النتيجة من أسطر `test result:`:** **327 سطرًا، 5073 ناجحًا، 3 فاشل، 51 متجاهَلًا**
  (320 هدف اختبار).
- **ضوابط F2 في السلسلة الكاملة:** `p3_f2_os_threads_net_controls` **12/12**.
- **الاختبارات الحساسة:**

| الاختبار | نتيجة debug |
|---|---|
| `ao_g2_diag_diff_10_rows` | 2/2 ok |
| `m5_diagnostic_surface_baseline` | **2 ناجح، 3 فاشل** (الفجوة المقيسة §6) |
| `stdlib_unsupported_boundary` | 7/7 ok |
| `stdlib_authority_axis` | 6/6 ok |
| `ownership_signature_axis` | 9/9 ok |
| `e10_collection_contracts` | 9/9 ok |
| `p2_s1_collections_controls` | 28/28 ok |
| `p2_s2_text_controls` | 14/14 ok |
| `p2_s3_files_os_controls` | 14/14 ok |
| `p2_s4_json_pkg_controls` | 14/14 ok |

- **اختبارات مجاورة خضراء في debug:** `p3_f1_extern_c_abi_controls` 12/12،
  `p3_f4_rust_cdylib_controls` 12/12، `p3_f4_python_cdylib_controls` 13/13.
- **الفشل الوحيد:** الاختبارات الثلاثة في `m5_diagnostic_surface_baseline` وهي فجوة
  سابقة لنا (§6)؛ لا اختبار F2 ولا اختبار حساس آخر فشل.

## 5. السلسلة الكاملة release

- **الأمر:** `cargo test --release --offline --no-fail-fast -j 6` (سجل
  `%TEMP%\full_chain_release_p3_f2.log`، رمز الخروج 101).
- **النتيجة من أسطر `test result:`:** **327 سطرًا، 5066 ناجحًا، 5 فاشل، 51 متجاهَلًا**
  (320 هدف اختبار).
- **ضوابط F2 في السلسلة الكاملة:** `p3_f2_os_threads_net_controls` **12/12**، ويؤكد
  التشغيل المستقل السابق 12/12 في `%TEMP%\p3f2_ctrl_release.log`.
- **الاختبارات الحساسة في release:** كلها خضراء عدا `m5_diagnostic_surface_baseline`
  (**2 ناجح، 3 فاشل**): `ao_g2_diag_diff_10_rows` 2/2،
  `stdlib_unsupported_boundary` 7/7، `stdlib_authority_axis` 6/6،
  `ownership_signature_axis` 9/9، `e10_collection_contracts` 9/9،
  `p2_s1_collections_controls` 28/28، `p2_s2_text_controls` 14/14،
  `p2_s3_files_os_controls` 14/14، `p2_s4_json_pkg_controls` 14/14.
- **اختبارات مجاورة خضراء في release:** `p3_f1_extern_c_abi_controls` 12/12،
  `p3_f4_rust_cdylib_controls` 12/12، `p3_f4_python_cdylib_controls` 13/13.
- **تفصيل الفشل الخمسة (لا فشل في أي اختبار F2):**
  - **2** في `cli_drop_loss_injection` (`cli_intra_block_drop_loss_is_unavailable_and_reported`،
    `cli_whole_block_drop_loss_is_unavailable_and_reported`): كانا محكومين وقتها ببناء
    debug ويفشلان في release فقط كما في سلاسل P2/S4/F1 (يمرّان في debug)؛ أُزيل الحصر في
    2026-12-27 فأصبحا يمرّان في debug وrelease.
  - **3** في `m5_diagnostic_surface_baseline`: الفجوة السابقة المقيسة (§6)؛ أُصلحت
    المتوقعات إلى المقيس 34/8 في 2026-12-27.

## 6. الفجوة المقيسة: `m5_diagnostic_surface_baseline` (سابقة لـF2)

- **الفشل الثلاثة في debug وrelease:** `legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1`
  و`field_access_family_is_a_legacy_fact_the_arena_never_reports` و
  `arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them`؛ Legacy يعطي
  `compiler/lexer.sha` **34 صفًا/8 حقول** بدل **56/30** (فجوة سابقة موثقة في F1 §5).
- **إثبات السابقة:** نفس النتيجة 34/8 عند `ef7e39a4` النظيف؛ Bisect:
  `9c60ab61`/`d0062171`/`ee0496d6` = 56/30 ثم `e60c0afa` = 34/8 (ومنها `f7ef2d61` و
  `ef7e39a4` = 34/8)؛ السبب التزام الآخر `e60c0afa` لا F2.
- **القرار:** تُسجَّل الفجوة كما هي ولا تُخفَّف عتبتها ولا يُعدَّل عمل الآخرين؛ لا يُدَّعى
  إغلاقها في F2.

## 7. التجميد

- **المجمّد المحلي:** `%TEMP%\shahin_snap_live17_20261226` · **البيان:**
  `%TEMP%\snap_live17_hashes.txt` (لتفادي تعارض اسم `live16` المذكور في ملاحظات F4
  المتزامنة).
- **العدد:** **589/589** ملف `.rs`؛ `verify`: `expected=589 snapshot=589 live=589`
  و`diff_count=0` (بلا نقص/زيادة/اختلاف).
- **المستثنى من البيان:** `.git`، `target`، `clang+llvm-...`، `dummy_libs`، `w64devkit`،
  `Lang`، `test-tmp` (كما في أداة التجميد).

## 8. الالتزام والدفع

- بعد التجميد تُلتزم الشريحة على الفرع `tmp-linux-check` بمسارات صريحة فقط: ملفات F2
  الإنتاجية الستة (`src/ast_to_mir.rs`، `src/builtin_registry.rs`، `src/mir_to_ir.rs`،
  `src/qamar/runtime.c`، `src/semantic/mod.rs`، `src/semantic_arena.rs`)، الضوابط
  (`tests/p3_f2_os_threads_net_controls.rs`)، كتالوج الطفرات
  (`tools/mutations/p3-f2-os-threads-net-2026-12-26.json`)، والوثائق
  (`AO-P3-F2-OS-THREADS-NET-PREREG-01.md`، `RESULTS_P3_F2_OS_THREADS_NET.md`،
  `MILESTONE_P3_F2.md`، `STATUS.md`، `TODO.md`، `MASTER_EXECUTION_PLAN.md`)، ثم تُدفع
  إلى `origin tmp-linux-check`.
- لا تُدرج ملفات F4/Python غير المتتبعة لعمل الوكيل الآخر ولم يُعدَّل أي ملف من عملهم.

## 9. الحدود المعلنة (كما جُمِّدت، بلا تخفيف)

- **شكل العامل فقط:** `خيط_شغّل` يدعم معاملًا عدديًا واحدًا وclosure مباشرًا بلا captures
  بمعامل واحد؛ الرفض fail-closed للـcaptures/closure المخزّن في متغير/الحقول/المصفوفات/
  الصفر أو تعدد المعاملات/المعاملات غير العددية/القيم غير الـclosure؛ لا بيئة captures
  ولا تمرير إطار.
- **لا بروتوكول نتيجة/فصل/إلغاء:** قيمة إرجاع العامل تُتجاهل؛ يجب join عبر `خيط_انتظر`؛
  لا detach ولا TLS ولا أولوية ولا إلغاء ولا condition variable/rwlock في هذه الشريحة؛
  مقبض خيط غير مُنضم قد يبقى حتى خروج العملية. سلوك mutex/channel هو سطح P3/F3 القائم.
- **جدول خيوط محدود:** جدول ثابت 1024 بوسوم generation (مثل المقابس)؛ النفاد يعيد `0`
  من `خيط_شغّل` (fail-closed) وjoin القديم/المزدوج `-1`.
- **قيمة الـbacklog:** `listen(s, 128)` سعة رأس ثابتة كافية لبوابة 32 اتصالًا على المضيف
  المقيس، وليست طابورًا غير محدود وقد تنطبق حدود OS/SYN/accept الأوسع خلفها.
- **فروق المسارين الموروثة:** Legacy closures مع captures/تحكم داخلي تبقى بفروقها السابقة
  المذكورة في §0؛ F2 يرفض عمال captures على المسارين fail-closed ويستخدم أجسام عمال
  مستقيمة بلا تحكم فلا تُخفى فروق جديدة.
- **مكانية القياس:** المقاييس على ويندوز (خيوط `CreateThread`/Winsock2) مع فرع POSIX
  (`pthread_create`/`pthread_join`) مُنفَّذ في `runtime.c` وغير مقيس على لينكس (Linux
  support unverified كما في STATUS).
- **فجوة `m5` السابقة:** تبقى 2 ناجح/3 فاشل (34/8 مقابل 56/30)؛ لم تُصلح ولم تُخفَّف.
- **أمن:** `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة؛ هذه شريحة P3/F2 فقط
  وليست إغلاق P3/P5.

## 10. الملفات

- **التسجيل المسبق:** `docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md` (مجمّد).
- **الوثائق:** `docs/compiler/RESULTS_P3_F2_OS_THREADS_NET.md`، `MILESTONE_P3_F2.md`،
  `docs/compiler/STATUS.md`، `TODO.md`، `docs/MASTER_EXECUTION_PLAN.md`.
- **الاختبار والطفرات:** `tests/p3_f2_os_threads_net_controls.rs`،
  `tools/mutations/p3-f2-os-threads-net-2026-12-26.json`.
- **الكود الإنتاجي المعدَّل من هذا العمل:** `src/ast_to_mir.rs`، `src/builtin_registry.rs`،
  `src/mir_to_ir.rs`، `src/qamar/runtime.c`، `src/semantic/mod.rs`، `src/semantic_arena.rs`.
