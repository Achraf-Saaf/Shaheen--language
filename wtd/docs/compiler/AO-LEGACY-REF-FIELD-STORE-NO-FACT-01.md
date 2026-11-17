# AO-LEGACY-REF-FIELD-STORE-NO-FACT-01 — التخزين في حقل عبر مرجع مشترك يُقبل ويُنفَّذ على المسار الافتراضي بلا حقيقة ملكية

**رقم العيب:** AO-LEGACY-REF-FIELD-STORE-NO-FACT-01  
**تاريخ التسجيل:** 2026-11-08  
**الخطورة:** فجوة أمان سلوكية على المسار الافتراضي (غياب حكم، لا فساد ذاكرة مُبرهن)  
**الحالة:** **مغلق ومقاس** (أُصلح 2026-11-08 بعد تدقيق الحزمة؛ السلسلة الكاملة في §5)  
**العلاقة:** E3 في `SH-UNIFICATION-01-RATIFICATION-REVIEW-2026-11-08.md`؛ امتداد لعائلة #133/#98/D-8

---

## 1. المشكلة

قاعدة الملكية المعلنة: **لا كتابة عبر مرجع مشترك `&T`** (رمز البوابة `OGA-DEREF-STORE-SHARED-REF`). الشكل المباشر `*س = 9` يُرفض على المسارين. لكن الشكل **الحقلي** `ن.س = 9` حيث `ن: &نقطة`:

- على **الساحة** (`--arena`): ترفضه البوابة بالرمز نفسه.
- على **المسار الافتراضي** (legacy، بلا `--arena`): **يُقبل ويُجمَّع ويُنفَّذ**، والبرنامج يطبع القيمة المكتوبة ويخرج بـ exit 9.

السبب: فرع إسناد الحقل في `src/ast_to_mir.rs:8148-8219` يحلّ `ن` إلى local المرجع ويبني `Place::Local { local: ref_local, projection: [Field] }` ثم يستدعي `lower_projected_field_store` — **بلا** استدعاء `record_deref_store_fact`. وتلك الدالة مربوطة فقط بشكلَي `*س = …` (`:8101` لـ`DereferenceExpression` و`:8123` لـ`PrefixExpression("*")`).

## 2. الشاهد المقاس

`.temp/slice138/w_fieldstore_shared.sha`:

```shahin
هيكل نقطة {
    س: عدد,
}

دالة اضبط(ن: &نقطة) {
    ن.س = 9
}

دالة رئيسية() -> عدد {
    متغير ج = نقطة { س: 1 }
    اضبط(&ج)
    أرجع ج.س
}
```

| المسار | النتيجة المقاسة (الثنائي `392e61de…`، شجرة M2، 2026-11-08) | السجل |
|---|---|---|
| `--arena` | `[OWNERSHIP GATE] REJECT` — `[OGA-DEREF-STORE-SHARED-REF]` | `.temp/slice154/audit2/fs_arena.out` |
| الافتراضي (legacy) | يُجمَّع ويُلَمّ ويُنفَّذ؛ `exit code: 9` (القيمة المكتوبة) — **قَبِل** | `.temp/slice154/audit2/fs_legacy.out` |

مقارنة الضبط: `w3.sha` (نفس القاعدة بشكل `*س = 9`) **مرفوض على المسارين** على الثنائي نفسه — أي أن الفجوة محصورة في الشكل الحقلي، لا في القاعدة ككل (`.temp/slice154/audit2/w3_{arena,legacy}.out`).

## 3. ما لا يُدَّعى

- لم يُبرهن تلف ذاكرة أو تحرير مزدوج في هذا الشاهد؛ القيمة سليمة.
- العيب هو **غياب الحكم**: لا تُسجَّل حقيقة `MirDerefStoreFact` فلا ترى البوابة الحدث، ولا يصدر تشخيص.
- لم يُعدَّل `src/` أثناء التدقيق الذي كشف العيب (عقد المراجعة §0.2). أي إصلاح يحتاج أمراً مستقلاً.

## 4. خطة إغلاق مقترحة (بقرار مستقل)

1. توسيع تسجيل الحقيقة: عند بناء موقع حقلي قاعدته local من نوع `Ref`، سجّل `MirDerefStoreFact` بالمصدر ونوع المُشار و`is_mut`/`is_raw` والموضع — قبل `lower_projected_field_store`.
2. اجعل البوابة وحدها تصدر الرفض `OGA-DEREF-STORE-SHARED-REF` (بلا تشخيص خفضي منافس — يحترم D-8).
3. اختبر: (أ) الشاهد أعلاه → رفض على المسارين؛ (ب) `&متحرك` → قبول وتشغيل؛ (ج) حقل متداخل `*ن.ح.س`؛ (د) مرجع خام `Pointer` → سلوكه المعلن.
4. أعد قياس: lib + الأهداف المصابة + G2 (يجب أن يبقى 136/10/0 أو أن يفسّر أي فرق) + G3.

**مرشَّح للترابط:** #98 (`AO-LEGACY-REF-STORE-INVISIBLE-01`) — تخزين عبر `&متحرك` يُسقط على legacy — قد يشارك نفس فرع الخفض؛ يُحسمان بعقد واحد.

---

## 5. الإصلاح المنفَّذ (2026-11-08)

**ما تغيّر — ملف واحد، 3 نداءات:**

1. دالة جديدة `record_projected_ref_store_fact` بجوار `record_deref_store_fact` (`src/ast_to_mir.rs`): تقرأ نوع الـlocal الأساسي في الموقع، فإن كان `Ref(inner, is_mut)` أو `Pointer(inner)` دفعت `MirDerefStoreFact` بالمصدر نفسه الذي تستخدمه الساحة (`ptr_place = Place::local_only(base_local)`، الموضع = طول تعليمات الكتلة الحالية)؛ وإلا لا تفعل شيئاً.
2. نداء في فرع السلسلة المتداخلة (`خ.د.اسم = …`) قبل `lower_projected_field_store`.
3. نداء في فرع الحقل المباشر (`ن.س = …`) قبل `lower_projected_field_store`.

**لماذا هذا يحترم D-8:** الخفض **يسجّل حقيقة فقط**؛ الحكم `OGA-DEREF-STORE-SHARED-REF` يصدر من `OwnershipForward` وحدها. لا تشخيص خفضي منافس أُضيف.

**الشواهد المقاسة على الثنائي المبني بعد الإصلاح (2026-11-08):**

| الشاهد | Legacy (المسار الافتراضي) | Arena | السجل |
|---|---|---|---|
| `w_fieldstore_shared.sha` (المذكور أعلاه) | **رفض**: `[OGA-DEREF-STORE-SHARED-REF]`، `deref_store_checked=1 violations=1`، rc=1 | رفض بالرمز نفسه والأرقام نفسها | `.temp/slice155/e3fix/fs_{legacy,arena}_gate.out` |
| `w3.sha` (الشكل `*س = 9`) | رفض كما قبل (ضبط: لا تغيير) | رفض | `.temp/slice155/e3fix/w3.{legacy,arena}.out` |
| `w_fs_mut.sha` (`&متحرك نقطة` → `ن.س = 9`) | **قبول وتنفيذ**، exit 9 (القيمة وصلت للمُشار) | قبول وتنفيذ | `.temp/slice155/e3fix/w_fs_mut.{legacy,arena}.out` |
| `w_fs_value.sha` (حقل على local قيمة) | قبول وتنفيذ، لا حقيقة (`checked=0`) | قبول | `.temp/slice155/e3fix/w_fs_value.*.out` |
| `w_fs_nested_shared.sha` (`خ.داخل.اسم = 9` عبر `&`) | **رفض** `OGA-DEREF-STORE-SHARED-REF` | رفض `AO-ARENA-REF-FIELD-STORE` (فجوة قدرة قائمة، لا ملكية) | `.temp/slice155/e3fix/w_fs_nested_shared.*.out` |
| `w_fs_nested_mut.sha` (`&متحرك` + سلسلة متداخلة) | قبول وتنفيذ exit 9 | رفض `AO-ARENA-REF-FIELD-STORE` (فجوة قدرة قائمة) | `.temp/slice155/e3fix/w_fs_nested_mut.*.out` |

**خلايا الانحدار:** `tests/contract_133_deref_store.rs` — ثلاث خلايا جديدة (e1 على المسارين، e2 قانونية `&متحرك`، e3 ضبط بلا حقيقة)؛ المجموع 11/11 خضراء.

**إعادة قياس السلسلة على الشجرة بعد الإصلاح (2026-11-08):**

| المحور | النتيجة | الدليل |
|---|---|---|
| lib | **2034 نجحت / 0 فشلت / 7 متجاهلة** | `.temp/slice157/suite_full/lib.log` |
| الخلايا الكاملة | **243 هدفاً، 4193 خلية ناجحة** (2159 تكامل + 2034 lib)، **38 اسماً أحمر** مطابقاً حرفياً لقائمة الأساس قبل الإصلاح (بلا أحمر جديد، وبلا اسم اختفى) | `.temp/slice157/run_suite_agg.sh` على `.temp/slice157/suite_full/*.log`؛ الأساس `.temp/slice153/red_names_baseline152.txt` |
| الخلايا المستهدفة | `contract_133_deref_store` **11/11** (كانت 8/8 + 3 جديدة)، `ownership_field_store` **11/11** | السجلات نفسها |
| G2 | الجدول **مطابق بالبايت**: 136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 UNPARSED | `.temp/uni_parity/suite_g2.log` (15:18–15:19 محلياً، بعد بناء الإصلاح 15:15) |
| G3 | **145 MATCH / 1 MISMATCH** على 146 برنامجاً فريداً (`compiler/combined.sha` فقط)، 13 نافذة طازجة، 0 spawn-failed | `.temp/uni_parity/g3_post/tranche_*.log` و`.temp/slice157/ALL_ROWS.post157.txt` |

**تحقّق الخلية الثالثة للعدد:** 4193 = **3962** خلية في 228 سطر `test result: ok` + **231** خلية ناجحة داخل 15 هدفاً أحمر جزئياً (`... FAILED. N passed`) — لا لبس في الجمع. وأُعيد تشغيل `quality_million_fuzz` وحده نظيفاً (2026-11-08 16:25 محلياً): **1 passed / 0 failed / 892.43s / rc=0**، ثم أُعيد التجميع فأعطى `targets=243` و`total_passed=4193` و`red_cells=38` و`NEW: none` و`FIXED: none`.

**إعادة صياغة خلايا (معلنة، لا إسكات):** ثلاث خلايا في `tests/ownership_field_store.rs` كانت تثبّت قبول التخزين عبر `&` **مشترك** على المسار الافتراضي (`reference_base_nested_field_store_reaches_the_pointee`، `deref_spelled_field_store_reaches_the_pointee`، `deref_spelled_nested_field_store_reaches_the_pointee`). صيغت من جديد بـ`&متحرك (خ)` مع الإبقاء على تأكيدات دلالة التخزين، وأُضيف في تعليق كل خلية أن الشكل المشترك صار مرفوضاً بـ`OGA-DEREF-STORE-SHARED-REF` (E3)، وأن الرفض نفسه مثبَّت في `contract_133_deref_store.rs`. السبب المقاس: بوابة الحكم الجديدة ترفض الشكل المشترك، فالخلية القديمة كانت تثبّت العيب لا القاعدة.

**الحالة:** **مغلق ومقاس** — لا يُعاد فتحه إلا بشاهد جديد ينقض أحد الصفوف أعلاه.

**ملاحظة ترابط:** #98 (`AO-LEGACY-REF-STORE-INVISIBLE-01`) لم يُمسّ في هذا الإصلاح: شكله `*س = قيمة` عبر `&متحرك` **كوسيط استدعاء**، وهو مختلف عن شكل الإسناد الحقلي المُصلَح هنا؛ يبقى بنداً مستقلاً.

**إحالات:** الحزمة v2.1 `SH-UNIFICATION-01-FINAL-RATIFICATION-PACKAGE.md`؛ ملحق A1 في `SH-UNIFICATION-01-RATIFICATION-REVIEW-2026-11-08.md`.

