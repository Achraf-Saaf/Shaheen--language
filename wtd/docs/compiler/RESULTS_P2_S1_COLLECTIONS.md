# RESULTS — P2/S1: المجموعات `متجه` / `خريطة` / `طابور` وملكيتها المشتقة

**التاريخ:** 2026-12-22 · **الشريحة:** P2 / S1 · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

في `src/semantic/mod.rs` (Legacy) و`src/semantic_arena.rs` (Arena):

- **اشتقاق Copy من نوع العنصر `T`**:
  - `ShahinType::is_builtin_collection_type(name, arity)` يحدد أسماء المجموعات المبنية
    (`متجه`/`vector`/`vec`، `طابور`/`queue`/`deque`، `خريطة`/`map`، …) وعدد معاملاتها.
  - Legacy: `is_copy_field_inner` لـ`ShahinType::Generic` يعيد Copy إذا كانت المجموعة
    مبنية وكل معاملاتها ملموسة (لا `Unknown` ولا `TypeVar`) وCopy؛ وإلا Move.
  - Arena: `type_properties_for_kind` لـ`ArenaTypeKind::Generic` يفحص الاسم والـarity
    ثم يشتق `is_copy` من `type_prop_map.is_copy(arg)` لكل معامل ملموس؛ `Unknown`/`TypeVar`
    fail-closed إلى Move؛ `is_drop` مشتق عبر `kind_needs_drop` (true للمجموعة لأنها تملك تخزينها).
- **Fail-closed لنوع العنصر غير المعروف**:
  - Legacy: `ShahinType::has_unknown_collection_param` + فحص في `analyze_var_statement`
    يرفض `متجه<نوع_غير_موجود>` صراحةً برسالة عربية.
  - Arena: فحص `Unknown` في مسار بناء نوع المجموعة (`collection_arity_for`/`canonical_collection`)
    وفي `visit_type_annotation` يرفض النوع عبر `self.error` و`valid=false`.
- **Drop sites**: كل متغير محلي من نوع مجموعة يُنتج Drop site واحدًا في MIR
  (المجموعة تملك مخزنها حتى لو كان عنصرها Copy).

**حدّ معلن (من التسجيل المسبق §2 note):** نداءات stdlib الحقيقية
(`push`/`read`/`enqueue`/`dequeue`) ما زالت ترفضها بوابة الملكية، لذا الضوابط تستخدم
**assignment proxies** (`متغير م2 = ق;`) لقياس قواعد Copy/Move نفسها. توسيع العمليات
الحقيقية خارج نطاق هذه الشريحة ولا يُدَّعى هنا.

## 2. الضوابط (28/28)

الملف: `tests/p2_s1_collections_controls.rs` — المسار الأساسي:
lexer → parser → normalizer → convert → SemanticArena → OwnershipPass، مع فحص
Legacy عبر `shahin::check` وفحص Drop sites عبر `shahin::check_with_drop_sites`.

### ضوابط العقد (1–12)

| # | الضابط | المتوقع |
|---|---|---|
| 1 | `p2_s1_vector_push_read_accepted` | `متجه<عدد>`: إسناد ثم إعادة استخدام مقبول |
| 2 | `p2_s1_vector_push_move_second_use_rejected` | `متجه<نص>`: الاستخدام الثاني بعد النقل مرفوض |
| 3 | `p2_s1_vector_push_copy_reuse_accepted` | `متجه<عدد>`: عنصر Copy يسمح بإعادة الاستخدام |
| 4 | `p2_s1_map_insert_lookup_accepted` | `خريطة<عدد، عدد>`: Copy يُقبل ويعاد استخدامه |
| 5 | `p2_s1_map_insert_move_reuse_rejected` | `خريطة<نص، عدد>`: مفتاح Move يُستهلك |
| 6 | `p2_s1_queue_enqueue_dequeue_accepted` | `طابور<عدد>`: Copy يُقبل |
| 7 | `p2_s1_queue_dequeue_move_transfer` | `طابور<نص>`: عنصر Move ينتقل ولا يعاد استخدامه |
| 8 | `p2_s1_vector_drop_sites` | `متجه<عدد>` يُنتج Drop site واحدًا (الدالة، المحلي، الكتلة، العبارة) |
| 9 | `p2_s1_map_drop_sites` | `خريطة<نص، عدد>` يُنتج Drop site واحدًا |
| 10 | `p2_s1_queue_drop_sites` | `طابور<عدد>` يُنتج Drop site واحدًا |
| 11 | `p2_s1_unknown_element_type_fail_closed` | `متجه<نوع_غير_موجود>` مرفوض في Legacy وArena |
| 12 | `p2_s1_nested_collection_copy_move_derived` | `متجه<متجه<عدد>>` Copy و`متجه<متجه<نص>>` Move |

### ضوابط تغطية الطفرات (13–16)

| # | الضابط | ما يثبته |
|---|---|---|
| 13 | `p2_s1_collection_push_move_vector_reuse_rejected` | رفض إعادة استخدام `متجه<نص>` |
| 14 | `p2_s1_collection_push_move_vector_reuse_rejected_2` | رفض إعادة الاستخدام (متغير إضافي) |
| 15 | `p2_s1_collection_push_move_vector_reuse_rejected_3` | رفض إعادة الاستخدام (متغيران إضافيان) |
| 16 | `p2_s1_projected_field_drop_site` | Drop الحقل المتبقي `["ب"]` بعد نقل الحقل `أ` (الكتلة 0، العبارة 8) |

### ضوابط Arena-native (12)

| الضابط | ما يثبته |
|---|---|
| `p2_s1_arena_uam_str_use_after_move_emits_code` | `نص` بعد النقل ينتج `E-USE-AFTER-MOVE` واحدًا باسم المتغير |
| `p2_s1_arena_uam_copy_number_reuse_no_move` | `عدد` Copy لا ينتج تشخيص نقل |
| `p2_s1_arena_uam_copy_vector_reuse_no_move` | `متجه<عدد>` Copy |
| `p2_s1_arena_uam_copy_queue_reuse_no_move` | `طابور<عدد>` Copy |
| `p2_s1_arena_uam_copy_map_reuse_no_move` | `خريطة<عدد، عدد>` Copy |
| `p2_s1_arena_uam_copy_nested_reuse_no_move` | `متجه<متجه<عدد>>` Copy |
| `p2_s1_arena_uam_collection_use_after_move_emits_code` | `قائمة<نص>` Move ينتج UAM |
| `p2_s1_arena_uam_vector_use_after_move_emits_code` | `متجه<نص>` Move ينتج UAM |
| `p2_s1_arena_uam_queue_use_after_move_emits_code` | `طابور<نص>` Move ينتج UAM |
| `p2_s1_arena_uam_queue_and_alias_names_resolve_as_collections` | `طابور`/`vector`/`vec`/`queue`/`deque` تُحل كمجموعات |
| `p2_s1_arena_uam_assignment_marks_moved` | الإسناد من نوع Move يعلّم المصدر منقولًا |
| `p2_s1_arena_uam_scope_state_is_per_scope` | حالة النقل داخل النطاق لا تتسرب للخارج |

### القياس

- debug: **28 passed; 0 failed; 0 ignored** (`%TEMP%\full_chain_debug_p2_s1.log`).
- release: **28 passed; 0 failed; 0 ignored** (تشغيل مستقل وضمن
  `%TEMP%\full_chain_release_p2_s1.log`؛ مع `stdlib_authority_axis` 6/6 و
  `stdlib_unsupported_boundary` 7/7 في release).

### الاختبارات المثبِّتة المجاورة (ضمن السلسلة الكاملة)

| الهدف | debug | release |
|---|---|---|
| `e10_collection_contracts` | 9 passed; 0 failed | 9 passed; 0 failed |
| `ao_g2_diag_diff_10_rows` | 2 passed; 0 failed | 2 passed; 0 failed |
| `m5_diagnostic_surface_baseline` | 5 passed; 0 failed | 5 passed; 0 failed |
| `stdlib_authority_axis` | 6 passed; 0 failed | 6 passed; 0 failed |
| `stdlib_unsupported_boundary` | 7 passed; 0 failed | 7 passed; 0 failed |
| `ownership_signature_axis` | 9 passed; 0 failed | 9 passed; 0 failed |

## 3. بوّابة الطفرات (killed 7/7، restored 7/7)

الكتالوج: `tools/mutations/p2-s1-collections-2026-12-19.json` · التقرير:
`target/mutation_gate/report.json`.

| الطفرة | الملف | الفشل | القاتلون المطابقون | الاستعادة |
|---|---|---|---|---|
| `p2s1-arena-str-copy-false-to-true` | `src/semantic_arena.rs` | 8 | 5 | بايت-مطابق |
| `p2s1-arena-number-copy-true-to-false` | `src/semantic_arena.rs` | 5 | 5 | بايت-مطابق |
| `p2s1-arena-collection-copy-forced-true` | `src/semantic_arena.rs` | 4 | 4 | بايت-مطابق |
| `p2s1-arena-collection-copy-forced-false` | `src/semantic_arena.rs` | 4 | 4 | بايت-مطابق |
| `p2s1-arena-collection-drop-true-to-false` | `src/semantic_arena.rs` | 3 | 3 (Drop sites) | بايت-مطابق |
| `p2s1-legacy-collection-copy-forced-true` | `src/semantic/mod.rs` | 7 | 7 | بايت-مطابق |
| `p2s1-legacy-collection-copy-forced-false` | `src/semantic/mod.rs` | 4 | 4 | بايت-مطابق |

كل طفرة تكسر ≥3 ضوابط من الضوابط المسجلة، وتُستعاد بصمة كل ملف بعد الطفرة بايتًا ببايت
(SHA-256 مطابق قبل الطفرة وبعد الاستعادة).

## 4. السلسلة الكاملة

- **debug:** `cargo test --offline --no-fail-fast -j 2` — **306 سطر `test result:`،
  4916 ناجحًا، 0 فاشل، 51 متجاهَلًا** (`%TEMP%\full_chain_debug_p2_s1.log`).
- **release:** `cargo test --offline --release --no-fail-fast -j 4` —
  **309 سطر `test result:`، 4930 ناجحًا، 2 فاشل، 51 متجاهَلًا** (استغرق 5872.8 ثانية؛
  `%TEMP%\full_chain_release_p2_s1.log`). الفشلان الحصريان وقتها في
  `tests/cli_drop_loss_injection.rs` (هدف واحد، اختباران) لأن خطّاف الحقن
  `inject_drop_loss_for_test` كان محروسًا ببناء debug فقط في `src/main.rs`
  (لم يكن يوجد في بناء release)؛ وهما يمرّان في debug ضمن السلسلة أعلاه. هذا فشل
  release تاريخي ومستقل عن P2/S1؛ أُزيل الحصر في 2026-12-27 فأصبح الاختباران يمرّان
  في debug وrelease. كل ضوابط S1 والاختبارات المثبِّتة المجاورة مرّت في release.

## 5. البصمات

| الملف | SHA-256 |
|---|---|
| `src/semantic/mod.rs` | `751A45DD48D8746FFBCFEE4F1B04A87A3B827B848B51A4783CE2049B919C93B1` |
| `src/semantic_arena.rs` | `B37AE69AF3B78E8D6AE0BB63E280127B39837E7AAF46ADFED90CFD0E1DC0292C` |
| `tests/p2_s1_collections_controls.rs` | `07577ADC96157ECD77B4AF06553C916809353DC38D19DAE16185C4B442AAF412` |
| `tools/mutations/p2-s1-collections-2026-12-19.json` | `87603BE027494C5CE4D2DBBDBAA121DA7838E9E60414D0A2E255C5EE3848EB43` |

نسخة فيزيائية مجمّدة بعد خضرة debug وقياسات release: `%TEMP%\shahin_snap_live10_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live10_hashes.txt`:
**571 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **571/571** (`diff_count=0`).

## 6. الحكم والحدود

- P2/S1 مغلقة قياسًا: اشتقاق Copy/Move للمجموعات من `T` على المسارين، وfail-closed
  لنوع العنصر المجهول، وDrop sites للمجموعات، مع 28/28 ضابطًا في debug وrelease،
  و7/7 طفرات كاسرة مع استعادة بايتية، والسلسلة الكاملة debug خضراء.
- السلسلة الكاملة release في القياس التاريخي ليست خضراء بالكامل: الفشلان معروضان أعلاه
  في اختبار `cli_drop_loss_injection` وحدهما (كان محروسًا ببناء debug وقتها). بعد
  إزالة الحصر في 2026-12-27 أصبح الاختباران يمرّان في debug وrelease والسلسلة الأخيرة
  5101 ناجحًا و0 فاشل (330 هدفًا).
- **حدّ معلن:** العمليات الحقيقية `push`/`read`/`enqueue`/`dequeue` عبر stdlib ما زالت
  محجوبة ببوابة الملكية؛ الضوابط تستخدم assignment proxies بحكم التسجيل المسبق.
- `e16_11` متجاهَل بحدّه المقيس (مسار الإنتاج عبر Legacy `ast_to_mir`).
- **P2 تبقى مفتوحة** لشرائح S2 (النصوص)، S3 (ملفات/مسارات/بيئة)، S4 (اختبارات وحدة
  وحزم)، وبوابة P2 (10 برامج حقيقية).
- لا `VERIFY_OK` للشجرة الحية، ولا `commit` ولا `push` بلا إذن صريح.
