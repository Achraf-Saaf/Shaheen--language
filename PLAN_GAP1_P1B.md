# GAP1 / P1-B — الحالة الفعلية (sandbox يُحدَّث لكل رسالة)

## المهمة الحالية
P1-B: جعل `قائمة<عدد> { ... }` ينتشر عبر الـsemantic layer:
literal node مُنوَّع (لا Unknown) + `struct_type_args == [عدد]` + instantiation request ت→عدد.
الاختبار: `test_gap1_p1b_semantic_propagation` في arena_to_mir.rs.

## ما تم
1. semantic_arena.rs `visit_struct_literal` (~L5381): أدخلنا قراءة `generic_args` من
   `Node::StructLiteral` عبر `arena.get(id)` وحسنّا fallback الـlegacy
   (name_str.contains('<')) — عقد P1-A مستهلك هنا بلا تغيير توقيع الـvisitor.
2. تصحيح قوس زائد في نفس الكتلة (الـcompile نجح).
3. arena_to_mir.rs: أعيد إضافة `test_gap1_invalid_receiver_rejected_no_placeholder`
   + اختبار `test_gap1_p1b_semantic_propagation`.
4. تشغيل الاختبار: تصل الكتلة generic الآن، لكن فشل عند:
   `INV-17 violation: illegal transition TypeId(14) from Ready to Frozen` في
   `commit_composite` — الـtid المعاد من `begin_composite_registration` أعد للتو
   tid موجودًا بحالة Ready (لأن `begin_composite_registration` يرجع TypeId_i عند
   تساوي kind مع مماثل مركّب سابقًا — سطر 676-680، يعامل الإدخال الحالي على أنه
   مشروع جديد رغم أنه جاهز).

## السبب الجذري المكتشف (بقراءة L674-687)
`begin_composite_registration` يفحص التطابق على `self.types` ويُرجع tid المطابق
(قد يكون Ready/غير محجوز) بدلًا من الإشاري المحجوز، ثم `commit_composite`
يستدعي `transition_state(Frozen)` فيفشل INV-17 على tid جاهز.

## الخطة للخطوة التالية
- قراءة `commit_composite` (L690+) ونطاق `visit_struct_literal` للكتلة المنشأة
  محليًا (inst_tid) لمعرفة اسم الـtid المطابق.
- بديل مرشح: داخل block التوليد في visit_struct_literal، استبدل
  begin/commit بـآلية آمنة: إن كان tid الناتج موجودًا ووصل `Linked/Ready` فعليًا،
  انتهِ بلا commit؛ وإن كان Declared فاتبع المسار الحالي. (لا تلمس
  `begin_composite_registration` نفسه — قواعد عامة، حراس INV-17 عالمية.)
  أو الأفضل ضمن قواعد الـsemantic: إنفاق direct `intern_type` لبناء tid واحد
  دون معاملة، ثم `named_types.insert` و`struct_type_args.insert`.
- قبل القرار: تثبيت ما إذا الـtid=14 هو `عدد` نفسه (لو كان كذلك، المركّب الجديد
  Struct(قائمه, [عدد]) يفترض أن يغير lookup للمتغير وليس الـprimitive).

## الخطوات التالية بعد هذا
- P1-C: تشغيل الاختبارات الخمسة gap1 في arena_to_mir.rs دون تعديل T1/T2
  (المتوقع: فشل بتوقعات `قائمة#...` → نحّلها `قائمه#...`، أو trace أدق).
- P1-D: body-with-ت gate (اختباران منفصلان: receiver عام + ت، وبدون ت).
- نهاية: P1 مصفوفة gates كاملة + regression + diff/proof للمدير، لا commit.

## نقطة ارتكاز تعمل
علامات مكالمة أمر الـtest (بنوافذ PowerShell–قمو Central):
```
$env:SHAHIN_LLVM_PREFIX='A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc'
$env:SHAHIN_W64DEVKIT='A:\wtd\wtd\w64devkit'
$env:CARGO_TARGET_DIR='A:\wtd.target-e17clean'
$env:Path='A:\wtd\wtd\w64devkit\bin;'+$env:Path
cargo test --lib test_gap1_p1b_semantic_propagation -- --test-threads=1 --nocapture
```
workdir: `A:\wtd.worktrees\e17_clean\wtd`