# RESULTS — P1/T1: monomorphization كامل وأخطاء arity المُشخَّصة (F-03)

**التاريخ:** 2026-12-17 · **الشريحة:** P1 / T1 (F-03) · **الحالة:** مغلقة قياسًا، بلا `commit`/`push`
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` مستمرة.**

## 1. العقد المقيس

بوابة T1 من `docs/MASTER_EXECUTION_PLAN.md §2`:

- monomorphization كامل: كل استدعاء عام يُستدَل أو يُصرَّح له بتخصيص واحد لكل مجموعة
  أنواع ملموسة (`عدد`/`نص`)، بلا استنساخ مكرر، وبلا تسريب `__unk`، والقالب غير المستدعى
  يُنتج صفر تخصيصات.
- أخطاء arity المُشخَّصة (F-03): المساران (Legacy + Arena) يرفضان arity القيمي الناقص
  والزائد برمز **E20005** وبصياغة موحّدة، ويرفضان استدلال الأنواع المتناقض/الناقص
  بحاجز **E20018** حيث ينطبق، وبلا استنساخ أو انهيار عند الرفض.
- بوابة المكتبة: 37/128 → ≥80/128 واجهة مدعومة بلا حيلة. القياس التشغيلي الأحدث:
  **93/128** (تفصيله في §6).

الضوابط تقيس المسارين مستقلين (`SemanticAnalyzer` و`SemanticArena`) لا عبر `check()`
المدمج، وتشغّل `ArenaToMir::generate_mir` للتحقق من أن «التشخيص» يعني «لا تخصيص» لا
«تخصيصًا لا يُخفض».

## 2. الفجوات والإصلاحات الإنتاجية

كل التعديلات على `src/semantic_arena.rs` و`src/semantic/mod.rs` (غير ملتزمة):

### 2.1 Arena: نقص arity القيمي كان يُستوفى بالاستدلال الخاطئ

`فجوة:` `foo(42)` على `foo<ت>(x: ت, y: ت)` كان يُقبل في Arena ويطبع 42، بينما Legacy
يرفضه بـE20005. السبب: فحص arity القيمي كان `actual_value_args > declared_value_params`
فقط (يمنع الزيادة ولا يمنع النقص)، ومسار الاستدلال كان يمرّر
`param_map.len() + deferred < expected` حيث `expected = infos.len()` بعدد المعاملات
النوعية (1) لا القيمية (2)، فيستنتج `ت=عدد` من الوسيط الأول ويستنسخ.

`الإصلاح:` في `semantic_arena.rs:11595` صار الفحص
`if actual_value_args != declared_value_params` يصدر
`"الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}"` (نفس صياغة Legacy) عبر
`error_coded(..., ErrorCode::type_error(5))`، ويضبط
`value_arity_mismatch = true` و`generic_soundness_failed = true`.
وفي `semantic_arena.rs:11927` صار شرط الاستنساخ
`else if !value_arity_mismatch && !param_map.is_empty()`، مع إبقاء مسار E20018 عند نقص
النوع غير المستدل (يحافظ على `mfc_a3` و`e16_09`).

### 2.2 Arena: تعارض ربط المعامل النوعي نفسه داخل الاستدعاء

`فجوة:` `foo(42, "نص")` على `foo<ت>(x: ت, y: ت)` كان يُنتج تخصيصًا بـ`@w_foo__ad`
غير قابل للخفض ويفشل `llc` بـ`use of undefined value`.

`الإصلاح:` في `semantic_arena.rs:11945` كشف تعارض ربط المفتاح نفسه في `param_map`:
يصدر `"تعارض أنواع لاستدعاء '{}': المعامل العام '{}' استُنبط مرة {} ومرة {} — يجب أن يكون
نوعاً واحداً"`، ويضبط `generic_soundness_failed = true`، ويمنع الاستنساخ.

### 2.3 Arena: turbofish بعدد أنواع خاطئ + arity غير العام

- في `semantic_arena.rs:11610` صار `explicit_type_arg_names.len() != expected` يضبط
  أيضًا `generic_soundness_failed = true` بعد رسالة
  `"لا يطابق عدد المعاملات النوعية الصريحة"`، فصار خطأ سلامة عامة يمنع MIR.
- في `semantic_arena.rs:12181` صار arity غير العام يصدر `error_coded` بـE20005
  بنفس الصياغة الموحّدة، بدل رسالة غير مرمّزة (`عدد المعاملات غير صحيح...`).

### 2.4 Legacy: تعارض الربط لم يكن يُبطل الاستنساخ

`فجوة:` في `semantic/mod.rs:8298` فشل توحيد نوع وسيط في دعوة عامة كان يُسجّل خطأ
E20003 لكنه لا يُبطل `generic_call_valid` ولا يضبط `generic_soundness_failed`، فيبقى
`foo(42, "نص")` يُسجّل `ت=عدد` في `required_instantiations`.

`الإصلاح:` عند `!unify && !coerce_mut_ref_argument` في دعوة عامة
(`is_generic_call`) يُضبط `generic_call_valid = false` و`generic_soundness_failed = true`،
فلا يُنشر تخصيص للدعوة الفاشلة.

**التحقق المباشر بالباينري (debug):** `foo(42)` → Legacy وArena كلاهما rc=1 مع E20005
المطابق؛ `foo()` → Legacy E20005، Arena E20005+E20018؛ `foo(42,7)` و
`foo(42); foo("نص")` → rc=0 للمسارين؛ `foo(42, "نص")` → الطرفان يرفضان («تضارب في
الأنواع» / «تعارض أنواع») بلا انهيار backend؛ `foo::<عدد, نص>(42)` → الطرفان يرفضان؛
`foo::<عدد>(42)` → الطرفان E20005.

## 3. الضوابط (15/15)

الملف: `tests/p1_t1_generic_arity_controls.rs` — 15 ضابطًا (كان 2)، كلها تقيس الطرفين
مستقلين؛ جانب Arena يفحص `instantiation_requests` (حقل `pub`)، و`has_generic_soundness_errors()`،
و`ArenaToMir::generate_mir` لعدّ أسماء `foo__*` وكشف `__unk`/ICE.

| # | الضابط | ما يثبته |
|---|---|---|
| 1 | `t1_arena_generic_missing_value_arg_is_e20005_no_instantiation` | Arena يرفض `foo(42)` بـE20005، حاجز السلامة مضبوط، صفر طلبات استنساخ وصفر تخصيص، بلا ICE/`__unk` |
| 2 | `t1_legacy_generic_missing_value_arg_is_e20005` | Legacy يرفض بالرسالة الحرفية `الدالة 'foo' تتوقع 2 معاملات، لكن تم تمرير 1`، وصفر تخصيصات مسجلة |
| 3 | `t1_generic_zero_args_diagnosed_both_routes` | `foo()` → E20005 + E20018 على Arena، E20005 على Legacy، بلا استنساخ |
| 4 | `t1_generic_overflow_value_args_is_e20005_no_instantiation` | الزيادة (`هوية(1, 2)`) مرفوضة E20005 على الطرفين بلا تخصيص (تجانس `s06`) |
| 5 | `t1_generic_valid_two_param_call_both_routes` | `foo(42, 7)` مقبول على الطرفين، تخصيص واحد `عدد` |
| 6 | `t1_generic_conflicting_call_bindings_rejected_no_specialization` | `foo(42, "نص")` مرفوض على الطرفين (تعارض/تضارب)، حاجز السلامة مضبوط، صفر تخصيص، بلا ICE |
| 7 | `t1_generic_monomorphization_two_concrete_types_distinct_instances` | `عدد` و`نص` → تخصيصان مختلفا الاسم على الطرفين |
| 8 | `t1_generic_monomorphization_dedups_repeated_same_type` | ثلاث دعوات `عدد` → تخصيص واحد مدمج |
| 9 | `t1_generic_explicit_and_inferred_share_one_identity` | `هوية::<عدد>(42)` و`هوية(42)` يشتركان في اسم التخصيص المطوَّل نفسه |
| 10 | `t1_generic_turbofish_type_arity_mismatch_rejected_both` | `هوية::<عدد, نص>(42)` مرفوض بالرسالة الدقيقة وحاجز السلامة على الطرفين |
| 11 | `t1_generic_explicit_value_arity_mismatch_rejected_both` | `foo::<عدد>(42)` مرفوض E20005 على الطرفين بلا تخصيص |
| 12 | `t1_generic_partial_inference_two_type_params_rejected_both` | `زوج(42)` على `زوج<أ, ب>(م: أ, ن: ب)` → E20005 + E20018 على Arena، E20005 على Legacy، بلا تخصيص |
| 13 | `t1_nongeneric_wrong_arity_rejected_both` | `bar(1)` غير العام → E20005 بنفس الصياغة على الطرفين |
| 14 | `t1_generic_call_return_type_is_concrete_for_callers` | عائد `هوية(42)` الملموس `عدد` يرضي `متغير ن: عدد` ويُرفض مع `: نص` على الطرفين |
| 15 | `t1_generic_uncalled_template_emits_no_specialization` | قالب عام غير مستدعى → صفر تخصيصات على الطرفين |

**شفافية:** في أول تشغيل للضوابط الموسّعة (15) فشل ضابطان:
`t1_generic_conflicting_call_bindings_rejected_no_specialization` كشف أن Legacy لا يضبط
`generic_soundness_failed` عند فشل التوحيد (أُصلح في §2.4)، و
`t1_generic_overflow_value_args_is_e20005_no_instantiation` كان يتوقع الاسم غير المطوي
`هوية` بينما المحلل يطبع الاسم بعد طيّ `ة→ه` (`هويه`)؛ صُحّح التوقع ليطابق قانون الطيّ
(§T4) دون حذف فحص الصياغة، وضابط `foo` (ASCII) يثبت الاسم حرفيًا. لم تُخفَّف أي عتبة.

القياس:

- debug: **15 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t1_debug.log`).
- release: **15 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t1_release.log`).
- اختبارات التأثير: `e16_monomorphization_authority` (13/13، 1 متجاهَل `e16_11` المعلَن)،
  `e15_generic_function_semantics`، `e1_or_adv`، `e1_or_adv_siblings`،
  `mfc_a3_generic_inference_barrier`، `gen_sound_legacy` — ضمن السلسلة الكاملة أدناه.

## 4. بوّابة الطفرات (killed 5/5، restored 5/5)

الكتالوج: `tools/mutations/p1-t1-2026-12-17.json` · التقرير: `target/mutation_gate/report.json`
· السجل: `%TEMP%\p1_t1_mutation_gate.log`.

| الطفرة | ما تزيله | القاتل | الفشل | الاستعادة |
|---|---|---|---|---|
| `t1-arena-arity-shortfall-disabled` | `!=` → `>` في فحص arity | 4 ضوابط (نقص/صفر/صريح/جزئي) | 4 | بايت-مطابق |
| `t1-arena-arity-mismatch-still-instantiates` | حرس `!value_arity_mismatch` | `t1_arena_generic_missing_value_arg_is_e20005_no_instantiation` | 2 | بايت-مطابق |
| `t1-arena-conflicting-bindings-accepted` | `if previous != ty` → `if false` | `t1_generic_conflicting_call_bindings_rejected_no_specialization` | 1 | بايت-مطابق |
| `t1-arena-turbofish-arity-diagnostic-disabled` | `&& explicit_type_arg_names.len() != expected` → `&& false` | `t1_generic_turbofish_type_arity_mismatch_rejected_both` | 1 | بايت-مطابق |
| `t1-legacy-arity-check-disabled` | `if arg_types.len() != params.len()` → `if false` | 5 ضوابط (Legacy/صفر/زيادة/جزئي/غير عام) | 6 | بايت-مطابق |

`--verify-only` أكد 5/5 مراسي بمرساة واحدة في الملف الصحيح؛ `--run` أعاد كل طفرة إلى
SHA-256 الأصلي (`restore_ok=True` لكل سجل).

## 5. السلسلة الكاملة

- **debug:** `cargo test --offline -j 2` — **301 سطر `test result:`، 4838 ناجحًا، 0 فاشل،
  51 متجاهَلًا** (`cargo-exit=0`، السجل `%TEMP%\full_chain_debug_p1_t1.log`). الزيادة
  عن جولة T5 هي الضوابط الـ13 الجديدة (4825 → 4838).
- **release (T1):** `cargo test --release --offline --test p1_t1_generic_arity_controls -j 2`
  — **15 passed; 0 failed; 0 ignored** (`%TEMP%\p1_t1_release.log`).

## 6. بوابة المكتبة القياسية (T1): 93/128

من `docs/compiler/SH-STDLIB-REACHABILITY-01.md` (وتحديثات `SH-FILES-SAFE-QUERIES-01.md`):

- إجمالي التصريحات الخارجية في ملفات `STDLIB_FILES` التسعة: **128**.
- التحليل الساكن: **94** لها ربط في السجل + خفض + runtime + نوع إرجاع، منها
  `مصفوفة_حرر` محجوبة **عمدًا** ببوابة E20024 (بلا صف ملكية) → **93** واجهة تعمل
  فعليًا على Legacy وArena.
- الـ34 الباقية موثقة خارج الدعم الشرعي: **30** `no_builtin` (بلا ربط/توقيع)،
  **1** `no_lower` (`منطقي_إلى_نص`)، **3** `no_ret` (بلا نوع إرجاع مثبت).
- 93 + 1 (مصفوفة_حرر) + 30 + 1 + 3 = **128**؛ العتبة ≥80/128 مُجتازة بـ**93/128**
  (73%) بلا حيلة وبلا تخفيف.

## 7. البصمات

| الملف | SHA-256 |
|---|---|
| `tests/p1_t1_generic_arity_controls.rs` | `535C8FF7AEAB03DC2991D3506CCAF98B0FBE7DAD8082EE1614A92FFD952F4DDF` |
| `src/semantic_arena.rs` | `136499EE2B08AA8C34EB7C83CBAB1B33983CD9002FC124699AAFC604030F764A` |
| `src/semantic/mod.rs` | `C5AEB8561400ABD3123DCAC2A39C7B190786D8E111C18BB89AC223FFECBB876B` |
| `tools/mutations/p1-t1-2026-12-17.json` | `DAA066D2A6DA495A62A2A6F5F8188CDE0AD9F0CFD90B0902722319E031B3E645` |

نسخة فيزيائية مجمّدة بعد خضرة debug+release: `%TEMP%\shahin_snap_live9_20261217`
(باستثناء `.git` و`target` وسلاسل الأدوات) مع `%TEMP%\snap_live9_hashes.txt`:
**560 ملف `.rs`**، وتطابقت البصمات مع الشجرة الحية **560/560** (`diff_count=0`).

## 8. الحكم والحدود

- T1 مغلقة بالضوابط والطفرات وعلى المسارين في debug وrelease، مع إصلاحات إنتاجية في
  `semantic_arena.rs` و`semantic/mod.rs`؛ بوابة المكتبة 93/128 ≥ 80/128.
- **P1 مكتملة الشرائح الخمس (T1–T5)** بلا `commit` ولا `push`؛ الحالة تبقى
  `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.
- `e16_11` يبقى متجاهَلًا بحدّه المقيس: مسار الإنتاج الافتراضي ما زال عبر `ast_to_mir`؛
  توحيد المسار شريحة هجرة مستقلة.
- الـ34 تصريحًا خارج الدعم (`no_builtin`/`no_lower`/`no_ret`) و`مصفوفة_حرر` (E20024)
  تبقى حدودًا معلنة، لا ادعاء دعم كامل.
- **لا `VERIFY_OK` للشجرة الحية**؛ `VERIFY_OK` يخص النسخة المجمّدة المعتمدة (§8
  `shahin_snap_merged`) فقط.
