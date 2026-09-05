# تقرير GAP1 — G1 (ownership) + G2 (canonical) — التنفيذ والتحقق

**الحالة:** اكتمل G1+G2 ثم **P1 (nested generic literal)** وفق المعتمَد PLAN_GAP1_G1G2.md.
بعد ثبوت الحاجة، أُذِن من المدير بالتعديلين المجمّدين T2/Phase-F — موثقّان بالعلامات أدناه.
**P1 الآن مفتوح وخضر:** نُفّذ إصلاح parser (الجذر: اندماج `>>`/`<<` في توكن lexical واحد Shr/Shl)
فتُستعاد عقد StructLiteral المعشّشة؛ المسّ الجديد في Region Phase-3 موسوم `GAP1-P1` ويُصارح به هنا.
**لا commit** — الحالة كما هي بانتظار موافقة المدير.
**الأخضر الكامل:** 1705/1712 pass، 0 fail، 7 ignored (lib الكلي).  GAP1: 11 pass / 0 fail / 0 ignored.

---

## 1) ما نُفّذ

### G1 — convert.rs (مساحة G1، غير ملموسة T1/T2)
- `convert_type_params` helper + pass2: `ImplDeclaration { type_name: قائمه, generics:[ت], methods:[م] }`
  — معامل struct يصل إلى الـimpl المركّب (يعالج «الخسارة» المسجلة في REPORT_G0).
- كنقطة تفتيش: `impl.generics == [ت]` في الاختبار الدائم `test_gap1_arena_contract_impl_generics_and_canonical`.

### G2 — semantic_arena.rs (مساحة semantic)
- تسجيل canonical في `visit_impl_declaration` للـ`ImplDeclaration { trait_name: None }`:
  `register_function("قائمه#م")` في CanonicalSymbolTable → `function_id=Some`.
- **G2-prepass** في `pre_register_functions` (semantic_arena.rs:569): مسح عقد Program لجمع
  `{struct}#{method}` قبل تحليل أي body. السبب القاطع (مُثبت بالتسلسل): `visit_program` يزور
  العقد بالترتيب `[Struct, Fn(main), Impl]` — يفحص body الـmain (الاستدعاء) قبل زيارة عقدة الـimpl؛
  بلا prepass يصل Path B بـ`function_id=None`. مسجّل التحقق في الاختبار الدائم.
- **إزالة طلب Type الكاذب** في `visit_struct_literal`: توقف دفع
  `InstantiationTarget::Type(...)` (Phase-3 المجمّد يعامله كاستدعاء فيرفع خطأ كاذب
  «Could not resolve concrete types for generic call: قائمه»). بقيت إشارة `type_id.is_none()` للخطأ.
- **هوية الفردية per-instance** (جذر الانهيار سابقًا): بنية literal تُسجَّل بنفسها عند العقدة
  (`set_node_type(id, Struct(قائمه,[حقول مستبدلة]))`) و`struct_type_args[inst_tid]=العوامل الملموسة`.
  و**أهم اكتشاف:** كان `named_types[name]=inst_tid` يُكتب فوق القاعدة — فيتأخذ `قائمه<نص>` الثاني
  بنيةَ `قائمه<عدد>` الأول فينهاران إلى مثيل واحد (كلا المثيلين نص). القاعدة تبقى canonical
  (حقول TypeVar) ولا يُكتب عليها — تمامًا كما نصّ المدير على نمط div/span.

### تعديلان مجمّدان T2/Phase-F (بإذن المدير — معلمَا بعلامة GAP1)
- **(a)** `arena_to_mir.rs` ~L3146 (Phase-F، StructLiteral): عند وجود أدلة generic يفضّل
  `semantic.type_of(expr_id)` (المثيل الملموس المسجل) على البحث بالاسم — البحث بالاسم يعيد
  القاعدة (حقول TypeVar) فتتسرب TypeVars إلى MIR (أزمة E0.3.1). هذا هو ما مكّن اختبار
  `distinct_instantiations` بالمرور فعلًا.
- **(b)** `arena_to_mir.rs` L2462-… (Phase-5, lower_method): الـreceiver/`ذات` أثناء monomorphization
  يُبنى بإحلال حقول البنية عبر `current_type_mapping` (الاستبدال العودي في تركيبة الـStruct)
  بدل البحث بالاسم → لا تسريب TypeVar في local#0 للمثيل المخصص.
  قياس: استبدال حقل بنية واحد عبر `mir_type_id_of` يدعم أسماء primitive — لا يمس الـA4 scope.

### P1 — nested generic struct literals `قائمة<قائمة<عدد>> {...}` (فتح البوابة المقفلة)
- **جذر الانهيار (مُثبت بالبروب):** في `قائمة<قائمة<عدد>>` يوحّد الـlexer `>>` في توكن واحد
  `Shr` و`<<` في `Shl` (lexer.rs:884-901). لمّا كان شقا probe/gather يعدّان كل `>`/`<` توكنًا
  مفردًا، انكسر الفحص والتجميع على المعمّق فصُنّف InfixExpression. `parse_type_name`
  (parser.rs ~2199-2260) هو النمط المرجعي القائم لتوسيع Shr/Shl إلى أنصاف.
- **parser.rs `probe_matches_generic_struct_literal`:** أُعيدت كتابته بتتبع العمق؛ نصف `>`
  إغلاق عند العمق 0 يختم قائمة الوسائط ويُنظر للاحقًا إلى `{`؛ الفواصل العليا تتطلب رؤية نوع؛
  الفواصل المعشّشة مقبولة؛ الأشكال الفارغة مرفوضة. البروب: convert.rs:475 يصدر StructLiteral
  بـ`generic_args=["قائمة<عدد>"]` لكلا المستويين.
- **parser.rs gather:** أُعيد بناء ماسح التجميع بتتبع العمق مع ذراعي Shr/Shl (Shr يدفع `>`
  نصفًا بنصف مع عمق>0؛ النصف الفائض عند يكون إغلاق القمة → يُدفع الوسيط ويُكسر مع بقاء المؤشر
  على Shr). التحقق الملتَقط: `قائمة<قائمة<عدد>>` و`قائمة<قائمة<عدد>, نصوص>` و`قائمة<عدد>`.
- **semantic_arena.rs `resolve_type_arg_string`** (~L3206): محلل وسائط نوعية عودي — يستخدم
  split_generic_annotation (L2757، تقسيم فواصل بوعي عمقي)، يجد القاعدة عبر named_types،
  يعوّض حقول TypeVar، وintern_type يدمج بالمثيل الداخلي. تخلّص من E0499 بحساب is_tv مسبقًا
  وفصل استدعاءات &mut المتداخلة. نقطة الاستبدال: `let concrete_kind = self.resolve_type_arg_string(type_name);`.
- **arena_to_mir.rs (Region Phase-3 — المسّ الجديد موسوم GAP1-P1):** الحارس
  `other if other.contains('<')` يُحيل إلى `resolve_type_name_to_shahin`، وفيه فرع تفكيك الاسم
  المعشّش (القاعدة + الداخل عبر المساعد الجديد `split_top_level_typed_args`) →
  `ShahinType::Generic(base, sub_args)`. تنويه: التحلل على مستوى السلسلة ألغى الحاجة لتسجيل
  الاسم الكامل في generic_structs (كان مُقدَّرًا سابقًا) — لا تصادم قواعد.
- **خريطة الـreceiver (Path B) لـ`ا.م()`:** الوسيطة المعشّشة تُطابق متغير النوع إلى المركّب
  الكامل عبر المساعد `receiver_typevar_for_arg` — البدائية تبقى ورقة (تطابق بوابات المستوى
  الواحد)، والمعشّشة تعطي `Generic(base, [resolve(arg)])` وهو نفس الاسم الكامل الذي تطلبه
  البوابة (`قائمة#م__g_w_x642x627x626x645x647g_w_x642x627x626x645x647ad`).
- **البوابة:** أُزيل `#[ignore]` عن `test_gap1_nested_parameterized_e2e` — تمر الآن.

### مصادر الاختبار canonical
- «متغير عنصر: ت» غير صالح في البنية العامة (Probe نحو الجذر: `متغير` يلتقطه
  `is_field_name_token` (parser.rs:219 المتضمن `Token::Var`) فيصير اسم حقل و`عنصر` نوعه،
  والطريقة تتسرب خارج البنية). المصادر الموحدة أصبحت `عنصر: ت` (إصلاح في الاختبار فقط — لا parser).
- الاسم الموحد ه-form «قائمه» في الاختبارات (lexer: `ة→ه`).

## 2) النتيجة القاطعة للجذر

- **آلية الترتيب:** بلا G2-prepass كان `function_id=None` عند زيارة body — فلا request يفوز.
  مع البروب أمعن: `instantiation_requests=[Function(قائمه#م،(ت،عدد))]` من Path B مباشرة.
- **آلية الانهيار (multi-instance):** الكتابة فوق `named_types` كانت تدمج
  `قائمه<عدد>` و`قائمه<نص>` في مثيل واحد → انهيار struct_type_args لآخر كاتب → توزيع خاطئ
  («نص» لكلا الاستدعاءين) → إنتاج `__ns` فقط. بعد الإصلاح: مثيلان مستقلان، وتوزيع صحيح،
  وMIR لكلٍّ حقلاه الملموسة.
- **قضية P1 — فتحت وحُلّت (P1 parser fix):** جذر التصنيف الخاطئ InfixExpression كان
  اندماج الـlexer لـ`>>` في توكن واحد فتباين شقا probe/gather على المعمّق؛ بعد توسيع
  Shr/Shl إلى أنصاف + تتبع العمق، تصنّف اللiteral المعشّش StructLiteral كاملة وينتج
  Phase-3/5 اسمَ المثيل المعشّش الصحيح (بوابة الاسم الكامل تمر). البوابة كانت مقفلة
  بعلامة `#[ignore]` مع السبب الكامل — أُزيلت العلامة مع إبقاء الاختبار (لم يُحذف).

## 3) النتائج

| السويت | النتيجة |
|---|---|
| `cargo test --lib gap1` | 11 passed، 0 failed، 0 ignored (المعشّش مفتوح) |
| `cargo test --lib arena_to_mir::tests` | 121 passed، 0 failed، 0 ignored |
| `cargo test --lib semantic_arena::tests` | 125 passed، 0 failed، 5 ignored |
| `cargo test --lib parser` + `convert` | 31+7 passed، 0 failed، 1 ignored (موروث) |
| `cargo test --lib` (الكلي) | 1705 passed، 0 failed، 7 ignored |

اختبارات GAP1 الفردية: concrete_receiver، distinct_instantiations، body-with-ت (لا GAP4)،
`invalid_receiver_rejected_no_placeholder`، `p1b_semantic_propagation`،
والعقد الدائم `arena_contract_impl_generics_and_canonical`.

## 4) ملفات ملموسة
- `wtd/src/convert.rs`: G1 (convert_type_params، pass2 generics=[ت]) — P1: لم يُمسّ emit (موجود).
- `wtd/src/semantic_arena.rs`: G2+prepass (L569)، تسجيل visit_impl، identity per-instance،
  إزالة طلب Type الكاذب — P1: `resolve_type_arg_string` (L3206) + نقطة الاستبدال.
- `wtd/src/arena_to_mir.rs`: تعديلا T2 المأذونان (علامة GAP1) + اختبارات GAP1 (7) + العقد الدائم
  — P1 (Region Phase-3، موسوم GAP1-P1): حارس المتضمن، فرع التفكيك في resolve_type_name_to_shahin،
  `split_top_level_typed_args` و`receiver_typevar_for_arg`.
- `wtd/src/parser.rs`: P1: إعادة كتابة probe + gather (تتبع العمق، توسيع Shr/Shl) — الجذر.
- `wtd/src/lexer.rs`: موقع اندماج Shr/Shl (884-901) — مصدر التشخيص، لم يُعدَّل.

## 5) ما يلي (بانتظار موافقتك)
1. إقرار التقرير ثم commit جلسة G1+G2+P1 (لا commit قبل الموافقة) — الملفات: parser.rs،
   semantic_arena.rs، arena_to_mir.rs + هذا التقرير.
2. P1 خضر (البوابة المقفلة سابقًا مفتوحة الآن، 11/0/0) — لا قضايا معلقة في النطاق المعتمد.
3. المُلاحظة: المسّ في Region Phase-3 (بخصوص P1) موسوم GAP1-P1 وموثّق أعلاه لإقرار المدير.