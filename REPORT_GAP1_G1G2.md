# تقرير GAP1 — G1 (ownership) + G2 (canonical) — التنفيذ والتحقق

**الحالة:** اكتمل G1+G2 وفق المعتمَد PLAN_GAP1_G1G2.md. بعد ثبوت الحاجة، أُذِن من المدير
بالتعديلين المجمّدين T2/Phase-F (فحص بنية literal + استبدال الـreceiver) — موثقّان بالعلامات أدناه.
**لا commit** — الحالة كما هي بانتظار موافقة المدير.
**الأخضر الكامل:** 1704/1712 pass، 0 fail، 8 ignored (lib الكلي).  GAP1: 6 pass / 0 fail / 1 ignored (مقفل بـP1).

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
- **قضية P1 (مفتوحة عمدًا، مقفلة بتوجيه):** `قائمة<قائمة<عدد>> {...}` يُصَّنف **InfixExpression**
  (Probe: `value_node=InfixExpression`, typed Boolean) لا StructLiteral — لا وجود لعقدة
  StructLiteral في المصدر المعشّش (PROBE-SL صمت، struct_type_args فارغ). هذا هو النمط الذي
  انتظر المدير رجوعه للواجهة (P1 parser fix). الاختبار `test_gap1_nested_parameterized_e2e`
  وُسِم `#[ignore]` بسبب P1 مع السبب الكامل، ويُفتح حين يفتحه P1 — لا يُحذف.

## 3) النتائج

| السويت | النتيجة |
|---|---|
| `cargo test --lib test_gap1` | 6 passed، 0 failed، 1 ignored (nested — P1) |
| `cargo test --lib arena_to_mir::tests` | 120 passed، 0 failed، 1 ignored |
| `cargo test --lib semantic_arena::tests` | 124 passed، 0 failed، 5 ignored |
| `cargo test --lib` (الكلي) | 1704 passed، 0 failed، 8 ignored |

اختبارات GAP1 الفردية: concrete_receiver، distinct_instantiations، body-with-ت (لا GAP4)،
`invalid_receiver_rejected_no_placeholder`، `p1b_semantic_propagation`،
والعقد الدائم `arena_contract_impl_generics_and_canonical`.

## 4) ملفات ملموسة
- `wtd/src/convert.rs`: G1 (convert_type_params، pass2 generics=[ت]).
- `wtd/src/semantic_arena.rs`: G2+prepass (L569)، تسجيل visit_impl، identity per-instance،
  إزالة طلب Type الكاذب.
- `wtd/src/arena_to_mir.rs`: تعديلا T2 المأذونان (علامة GAP1) + اختبارات GAP1 (6) + العقد الدائم.
- `wtd/src/parser.rs / ast.rs / ast_arena.rs / normalizer.rs`: من جلسات سابقة (P1-A) — لم تُلمس اليوم.

## 5) ما يلي (بانتظار موافقتك)
1. إقرار التقرير ثم commit جلسة G1+G2 (لا commit قبل الموافقة).
2. P1: nested generic literal → يحتاج P1 parser fix ليفتح الاختبار المقفول (قضية مستقلة).
3. لا تتطلب حالة البقاء أي مسّ إضافي بـT1 (Phase-3/5) — التوزيع عبر Path B فقط.