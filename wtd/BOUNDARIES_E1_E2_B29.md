# حدود الضمان E1/E2 — بعد بوابة P0 (B29)

**التاريخ:** 2026-11-29 · **الأساس:** B28 المغلقة (`CHAIN_OK` + `VERIFY_OK`) وP0 المغلق تقنيًا.
**القاعدة:** كل بند في E1 له مصدر قياس مذكور؛ ما لا مصدر له يُسقط إلى E2 أو يُحذف.

---

## E1 — ما يضمنه النظام الآن (مقيس على الشجرة المجمّدة)

| # | الضمان | الحدّ الدقيق | الدليل |
|---|---|---|---|
| E1.1 | **إحصاء أشكال الملكية بلا صمت** | 33 شكلًا × مسارين (legacy، `--arena`) = 66 خلية؛ كلها مصنّفة: 40 `Accepted` / 26 `Refused`؛ `silent = 0` | `tests/b27_ownership_census_controls.rs` (8 ضوابط، 66 تشغيلًا) داخل السلسلة: ناجح |
| E1.2 | **لا استعارة محلية تبقى معلّقة** | مخزن عبر `Deref` يُفرّغ خرائط الثوابت في `mir_canonicalize` و`mir_optimize`؛ برنامج B02 يطبع `["7"]` | ضابط `b28_*` + probe `pre_defects.json`/`post_defects.json` |
| E1.3 | **مؤشر خام قانوني لا يُرفض** | `مؤشر`/`رمز`/`Pointer` ⇒ `Pointer(Byte)`: Copy، بلا Drop؛ F01 `Accept` بلا رمز على المسارين | `src/semantic_arena.rs::resolve_pointer_annotation`؛ ضوابط B28 |
| E1.4 | **كل رفض ملكية مسمّى** | رفض `nll::validate_moves` يحمل `OwnershipDiagKind::classify(..).code()`؛ لا رفض بلا رمز | `src/nll.rs` + `tests/b28_ownership_defects_controls.rs` (A05) |
| E1.5 | **رموز مملوكة بدل رمز مُحمَّل** | `E40012` لـ`MIR_ARRAY_PUSH_ALIAS`، `E30013` لـ`OWN_DANGLING_REFERENCE`؛ `E40001` يبقى لتعارض اقتراض/بنية MIR | `src/diagnostic.rs`، عقد `ownsec_copy_move_authority` |
| E1.6 | **استقرار السلوك على corpus 146 برنامجًا** | G3 146/146 `MATCH` بايت-مطابق؛ G2 `verdict.tsv`/`outcomes.tsv` بايت-مطابق (137 `AGREE` / 9 `SAME_VERDICT_DIFF_SET`) | `chain_b28/g3/ALL_ROWS.txt`، `chain_b28/g2/*.tsv` |
| E1.7 | **لا تراجع في السلسلة** | 281 هدفًا / 4468 أخضر / 45 متجاهلًا / 17 أحمر بأسماء B27 نفسها؛ gate 211/211؛ lib 2058/0/7 | `chain_b28/grade.log`، `freeze/b28/verification.json` (3367 فحصًا) |

**حدود E1 نفسها:** كل ما سبق مقيس على **ثنائي واحد مجمّد** لسطحَي legacy/arena وعلى corpus 146؛ ليس تعديلًا لـ`INV-SEC-*` كلها ولا ادعاء إثبات شكلي (formal proof).

---

## E2 — ما هو **خارج** الضمان (لا يجوز الاستناد إليه)

| # | خارج الضمان | لماذا الآن |
|---|---|---|
| E2.1 | **الأمان التصديقي** | لا مراجعة أمنية مستقلة، لا برامج خصومية مصممة لكسر fail-closed، لا fuzzing أمني. B28 قاسَ سلوكًا لا مقاومة. |
| E2.2 | **سلامة المؤشر الخام عبر التخصيص/الإفلات** | `Pointer(Byte)` يحلّ مشكلة التصنيف (Copy/بلا Drop) **لا** مشكلة provenance: المؤشر لا يحمل حياة، وإعادة استخدام عنوان محرَّر لا تُرفض وقت الترجمة؛ التفريغ يبقى مسؤولية `unsafe`. |
| E2.3 | **التزامن** | `INV-SEC-20` تعتمد على فاحص الاقتراض؛ لا نموذج خيوط/ذرّات مقيس في هذه الشريحة. |
| E2.4 | **FFI / OS / الشبكة** | لا تغطية في B22–B28؛ `SAFE_FFI_CONTRACT` وثيقة نية لا قياس. |
| E2.5 | **حدود تشخيص الاستهلاك المتبقية بعد #30** | أُغلق #30 قياسًا (2026-12-29): `E30003` موحّد على المسارين وCLI/JSON/LSP، و`OGA-UAM-USE`/`OGA-UAM` مساحة بوابة ثابتة منفصلة موثّقة في `SECURITY_MODEL.md` (قسم «Diagnostic Code Ownership»). يبقى خارج التوحيد `E-USE-AFTER-PARTIAL-MOVE` (`UseAfterPartialMove`) و`E-OWNERSHIP` للرسائل غير المعروفة/whole-struct بعد نقل حقل/رفض dangling على Arena (حدود معلنة بلا تخفيف). الإحصاء لا يعتمد على توحيدهما. الدليل: `docs/compiler/RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`. |
| E2.6 | **الملاحظة وقت التشغيل** | parity observable: 16 `MATCH` فقط من 146؛ 107 `CONTRACT-DIFF` و23 `NOT-OBSERVED` (بلا drift جديد). أي ادعاء «سلوك متطابق» يقتصر على G3/G2 لا على المخرجات المرصودة. |
| E2.7 | **أشكال غير مغطاة** | العمق المتداخل 3+ (شكل 1)، وبقايا شكل 3 (الطفرات المُزاحة، `element_handle`، `free_with_drop`، `drop_elements`) — خارج الإحصاء المعلن. |
| E2.8 | **الأدوات والإنتاج** | لا P4 (أدوات)، لا بناء تصديقي P5، لا `commit` مثبت تاريخيًا لهذه الشرائح قبل `93ce5ae7`. |
| E2.9 | **حدود القياس** | G2 137/9 يعني 9 صفوف «نفس الحكم، مجموعة رموز مختلفة» — مقبولة صراحةً، ليست تطابقًا. |

---

## قرار

- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` تبقى.** E1 يبرّر «لا تُشحن بأمان» فقط بمعنى أن العيوب المقيسة أُغلقت؛ E2 يمنع أي ادعاء أمان إنتاجي.
- **رفع `CAUTION`** (P5): مستقل عن B29 ويتطلب E2.1 + E2.2 (provenance/unsafe) + E2.3 على الأقل، مع تكرار مستقل للسلسلة على نفس المصادر.

## المراجع

`P0_GATE_DECISION_B28.md` · `.temp/regress/w21_option_b/RESULTS_B28.md` · `freeze/b28/verification.json` ·
`spec/04_ownership.md` · `MEMORY_MODEL.md §5` · `SECURITY_MODEL.md` (قسم «رموز الملكية» المضاف في B29).

## 2026-12-31 — Aggregate ownership invalidation (Copy fields included)

- Legacy (`src/semantic/mod.rs`): partial move is now recorded for every field move, including Copy fields.
- Arena (`src/ownership_pass.rs`): whole-struct use after a field move is now rejected even when the struct type is Copy.
- New control test: `tests/struct_use_after_field_move_both_routes.rs` (expects rejection on both routes).
- Diagnostics unchanged: Legacy `E30001` (`UseAfterPartialMove`), Arena `E-OWNERSHIP`.
