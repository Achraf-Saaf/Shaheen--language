# SH-ACTION-PLAN-01
## خطة القيادة والتنفيذ لشاهين — النسخة 1
**التاريخ:** 2026-11-03  
**المستودع:** `A:\wtd\wtd`  
**الفرع:** `milestone/i9.3`  
**HEAD عند إعداد الخطة:** `df1efa21163294ed85ada81906b8ae34d5020691`  
**الحالة الأمنية:** `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`

---

## 1. التفويض والهدف

أتولى القيادة المعمارية، ترتيب المسارات، ضبط العقود، مراجعة أدلة الفرق، وتحديد قبول/رفض الإغلاق. التنفيذ يتم داخل نطاقات محددة، مع عدم نسبة تغييرات الفرق إلى جهة أخرى وعدم الكتابة فوق عمل قائم.

هدف شاهين ليس مجرد مترجم يقبل الكلمات العربية؛ الهدف لغة:
- عربية الأصل في تجربة الكتابة والتعلّم.
- متوافقة عالميًا عبر C/C++ وRust وPython وC ABI/FFI وواجهات النظام والشبكات وقواعد البيانات وGPU/Cloud.
- مفهومة للمبتدئ والطفل، ومعبّرة للمهندس والمطور المحترف.
- قابلة للتحقق والتحليل والتفسير بواسطة أدوات الذكاء الاصطناعي، دون جعل الذكاء الاصطناعي بديلًا عن صحة المترجم.

سهولة الكتابة لا تُشترى بغموض نحوي أو ضعف في الملكية. نبني طبقات مساعدة وتجربة IDE تعليمية قبل توسيع النحو بلا عقد.

## 2. لقطة الحالة — أدلة لا افتراضات

### 2.1 المستودع

- الفرع: `milestone/i9.3`.
- HEAD: `df1efa21163294ed85ada81906b8ae34d5020691`.
- الشجرة ليست نظيفة: آخر عدّ قبل suite65 أظهر 848 مدخل Git، منها 378 تعديلًا في ملفات متعقبة و470 ملفًا غير متعقب، ولا تغييرات staged.
- لا يجوز تفسير حالة الشجرة الحالية على أنها ناتج فريق واحد؛ توجد تغييرات متزامنة من مسارات IDE والملكية واستنتاج نوع الإرجاع.
- suite65 تعمل في هدف بناء معزول، مع manifest SHA-256 قبل التشغيل لـ57,832 ملفًا من مصادر/اختبارات/إعدادات المسارات المحددة. ستُعاد البصمة بعد اكتمال الجولة للتحقق من ثبات الشجرة.

### 2.2 الملكية — الحالة الحالية

- البوابة ترفض الحالات غير السليمة على المسارين وفق الأدلة المقدمة، لكن النظام غير مكتمل ولا يجوز وصفه بأنه آمن إنتاجيًا.
- B4: `AO-ARENA-LOOP-BODY-DROP-01` عولج في `src/arena_to_mir.rs`، وأضيفت حالات قبول/رفض في `tests/arena_loop_scope_drop.rs`.
- B4 لديه الآن 11 اختبارًا مخصصًا: تكرار while/for، صفر دورة، break، continue، نطاق متداخل، نقل مالك محلي، إرجاع مالك من الحلقة، إرجاع من فرع داخل الحلقة، رفض UseAfterMove، ورفض projected return.
- تشغيل موحد موجّه على GNU: `arena_loop_scope_drop 11/0`, `ownership_loop_move 6/0`, `cli_ownership_loop_cells 5/0` = **22/0**.
- `cargo test --target x86_64-pc-windows-gnu --locked --no-fail-fast --lib`: **1977 ناجح / 0 فاشل / 7 متجاهلة** في جولة suite65 الجارية.
- suite65 التكاملية: 201 هدفًا؛ الجولة لم تكتمل عند إعداد هذه النسخة.
- لا يُغلق B4 رسميًا إلا بعد اكتمال suite65 ومراجعة البصمة/النتائج.

### 2.3 الفجوات المعروفة في برنامج الملكية

1. سجلات الاستعارة في Arena غير منتجة بعد؛ سجلات النقل وحدها لا تكفي.
2. الإسقاطات الجزئية/المتداخلة ما زالت fail-closed؛ لا نوسعها دون عقد إسقاط جزئي وأدلة.
3. القاموس/المصفوفة وبعض المحتويات القياسية غير مسجلة بالكامل في الملكية.
4. طباعة الهياكل في Arena تحتاج إصلاح خفض MIR.
5. توجد أعمال إضافية على drop witnesses ومواضع التشخيص وTCB.

### 2.4 اللغة وIDE — أدلة التدقيق

- HFL-01/HFL-01A يثبتان أن السلطات المعجمية متعددة وليست موحدة: lexer وLSP وsemantic resolver وCopy scalars وstdlib وغيرها.
- CLI افتراضيًا Legacy، بينما IDE يختار Arena افتراضيًا. لا يوجد افتراضي موحد؛ لا نقلب أيًا منهما قبل parity evidence.
- مسح التهجئات الأولي وجد 15 مجموعة تتلاقى بعد تطبيع lexer الحالي، لكنه لم يثبت تصادمًا داخل الملف نفسه. لا نغيّر سياسة التطبيع قبل مسح نطاقات فعلي.
- الحركات محفوظة في قيمة المعرّف حسب قراءة lexer الحالية؛ لا يصح وصفها بأنها محذوفة.
- قياسات المحجوزات تختلف بين HFL-01 وHFL-01A (100/99 مقابل 111/110)، ويجب توحيد اللقطة وطريقة القياس.
- IDE: CodeMirror 6 وRTL موجودان جزئيًا؛ وحدة الأعمدة مختلفة بين byte offsets وUnicode scalar وUTF-16 وgrapheme display. وجود محوّل LSP لا يثبت أن كل التشخيصات تمر به أو أن LSP موصول فعليًا.
- LSP لديه كود handlers/stdio، لكن لا يوجد حتى الآن إثبات تشغيل end-to-end.
- stdlib: القياس الحالي يذكر 128 تصريحًا في المقدمة، 37 تعمل و91 محجوبة؛ لا نعرض الأسماء المحجوبة كميزات مكتملة.

## 3. قواعد القيادة وعدم التداخل

كل مسار يتبع:
**Authority → Invariants → Evidence → Exclusions → Acceptance Criteria → Approval → Implementation → Live Evidence → Closure Review → Next Track.**

قواعد إلزامية:
1. لا تعديل لملف يملكه مسار آخر دون تنسيق صريح.
2. لا suite على شجرة متغيرة دون manifest قبل/بعد.
3. لا commit أو reset أو clean أو stash أو checkout إلا بعقد مستقل.
4. لا تغيير default compiler path قبل parity.
5. لا تخفيف للبوابة لتجميل أرقام الاختبارات.
6. لا إعلان أمان إنتاجي قبل اكتمال borrow/drop/lifetime evidence.
7. لا تشغيل cargo/npm/build بالتوازي على target مشترك.
8. لا تخلط نتائج Legacy وArena، ولا نتائج GNU وMSVC دون تسجيل الهدف الفعلي.
9. الاختبار الذي يرفض برنامجًا سليمًا عيب حقيقي، والاختبار الذي يقبل برنامجًا غير سليم عيب سلامة أعلى خطورة.
10. لا نغلق شريحة بعد نجاح اختبارها فقط؛ نحتاج negative controls وregression evidence ومراجعة مستقلة.

## 4. توزيع المسارات

| المسار | المالك التشغيلي | النطاق | الممنوع |
|---|---|---|---|
| Architecture / Program Control | ChatGPT lead | العقود، ترتيب الأولويات، مراجعة الأدلة، قبول الإغلاق | تعديل متزامن لملفات الفرق بلا تنسيق |
| Ownership / Safety | فريق الملكية + مراجعة معمارية | MIR records، borrow/drop/move/lifetime، gate witnesses | ميزات جديدة تتجاوز بوابة الملكية |
| IDE / UX | فريق IDE | RTL، المؤشر، الأعمدة، diagnostics، completion، run/stdin | تغيير دلالات compiler أو ملكيته |
| Return Type Inference | فريق Team 3 | نوع الإرجاع والتكامل المرتبط به | تعديل ملفات Arena/Ownership أثناء suite مجمدة |
| AI Assistant | مؤجل إلى ما بعد استقرار العقد | شرح، تشخيص، اقتراح، تعليم، generation validation | أن يغيّر AST/IR أو يتجاوز compiler gate |

### ملفات تعارض معروفة

- `src/arena_to_mir.rs`: B4/ownership scope cleanup — لا تعديل متزامن دون مراجعة.
- `src/semantic_arena.rs`, `src/semantic/mod.rs`, `src/ast_to_mir.rs`: مناطق مشتركة مع type inference والملكية؛ تتطلب حجزًا واضحًا قبل التعديل.
- `src/mir_to_ir.rs`: مستثنى من B4؛ لا يُفتح لإصلاح B4.
- `shahin_ide/src/**` و`shahin_ide/src-tauri/**`: فريق IDE فقط، مع عقد إحداثيات مشترك.

## 5. ترتيب التنفيذ

### Track 0 — تثبيت الحقيقة (جارٍ)

- إكمال suite65 على target GNU مع isolated target directory.
- فحص كل نتيجة لكل test target، لا الاكتفاء بعدد إجمالي.
- مقارنة manifest قبل/بعد؛ أي تغيير في ملفات المصدر/الاختبارات/الإعدادات أثناء الجولة يبطل وصف الجولة بأنها على شجرة مستقرة.
- حفظ HEAD والفرع وحالة Git والهدف المستخدم في التقرير.
- لا commit في هذه المرحلة.

**بوابة القبول:** suite65 مكتملة، كل الأهداف مصنفة، manifest ثابت، والنتائج الحمراء محددة بأسماء الاختبارات.

### Track 1 — إغلاق B4

- مراجعة مستقلة لتغييرات `drop_scope_locals` و`drop_all_active_locals`.
- تأكيد أن Return whole-local لا يتلقى Drop أو StorageDead قبل terminator.
- تأكيد أن بقية locals في النطاق ما زالت تُسقط، وأن gate reports تبين drop_violation=0 وdblfree_violation=0.
- مقارنة Legacy/Arena حيث توجد حالة مقابلة.
- إغلاق B4 فقط بعد suite65 المستقرة.

**بوابة القبول:** reproduction، root cause، patch scope، 11 B4 tests، negative controls، suite65 stable، review.

### Track 2 — Borrow Records في Arena

- تعريف مصدر الحقيقة لكل BorrowRecord: المكان، النوع/المنطقة، القرض، نقطة الإنشاء، نقاط الاستخدام، نهاية العمر، alias/projection relation.
- إثبات parity مع سجلات النقل وعدم إسقاط حقائق الاستعارة.
- اختبارات immutable/mutable، conflict، reborrow، nested scopes، loop/back-edge، early return، projection.
- ربط السجلات بالبوابة؛ لا سجلات شكلية لا يستهلكها verifier.

**ممنوع:** تليين القواعد أو اعتبار absence of record نجاحًا.

### Track 3 — Projection Guard

- حصر أنواع الإسقاط المدعومة بدقة.
- تعريف partial move/drop contract قبل الكود.
- إبقاء projected return/partial drop مرفوضًا حتى يثبت سلامته.
- إضافة اختبارات قبول ورفض، مع شاهد لكل رفض.

### Track 4 — Collections وstdlib ownership

- تسجيل قاموس/مصفوفة ومحتوياتها في ownership model.
- عقد insert/get/remove/clear/clone/drop.
- فصل تصريح stdlib عن التنفيذ: كل اسم إما implemented، planned، أو removed.
- لا 91 تصريحًا محجوبًا يُعرض كأنه يعمل.

### Track 5 — Trait Print وMIR lowering

- إصلاح generic struct printing على Arena.
- ضمان أن أي builtin/trait لا يُخفض بصمت إلى لا شيء.
- parity بين Legacy/Arena ومخرجات صحيحة للأنواع.

### Track 6 — HFL-01B: عقد اللغة وتجربة الكتابة

- توحيد السلطات المعجمية في registry قابل للتوليد والتحقق.
- تثبيت سياسة Unicode/identifiers/reserved aliases/versioning.
- توحيد compiler path وdiagnostic spans.
- تحديد سطح تعليمي مبسط لا يضيف غموضًا إلى grammar.

### Track 7 — IDE

ترتيب الإصلاحات:
1. عقد موحد للإحداثيات: byte spans canonical، UTF-16 عند LSP/CodeMirror، grapheme للعرض فقط.
2. cursor/selection/RTL وUnicode mixed text.
3. diagnostics end-to-end: source span → LSP/IDE marker → click-to-position.
4. completion/hover/signature help من registry واحد.
5. run/stdin/build/test workflow مع إظهار compiler path والنتائج.
6. اختبارات بصرية وتفاعلية على Tauri، لا الاكتفاء باختبارات Rust.

### Track 8 — AI داخل IDE

لا fine-tuning قبل استقرار:
- syntax/semantic contract،
- compiler diagnostics API،
- formatter/linter،
- test runner،
- safe code action protocol.

النموذج المقترح أولًا مساعد صغير/متوسط للتفسير والتعليم والتشخيص وإكمال السياق، مع validator إلزامي من compiler؛ لا يملك سلطة اعتماد البرنامج أو تجاوز الملكية.

## 6. سجل القرارات المعمارية العشرة — توصيات غير معتمدة

| # | السؤال | التوصية الحالية | الحالة |
|---:|---|---|---|
| 1 | هل نطوي ة/ه والهمزات/ى؟ | NFC فقط؛ لا طيّ لهوية معرّفات المستخدم؛ aliases صريحة للمحجوزات | يحتاج ratification |
| 2 | الحروف الفارسية/الأردية؟ | السماح وفق Unicode identifier rules دون مساواة صامتة بـي/ك العربية | يحتاج ratification |
| 3 | هل Move في parameters سطح عام؟ | إبقاؤه داخليًا/محدودًا حتى يثبت العقد وتُوثق syntax | يحتاج ratification |
| 4 | المسار الافتراضي Legacy أم Arena؟ | لا نقلب default؛ نجعل الاختيار ظاهرًا حتى parity | توصية مرحلية |
| 5 | Result و? | أولوية عالية بعد عقد propagation/error؛ لا نعلن ? قبل parser+semantic+Arena | يحتاج ratification |
| 6 | اختصار declaration مثل س=95؟ | إبقاء متغير صريح؛ التبسيط عبر IDE templates/learning mode | توصية |
| 7 | 91 تصريح stdlib محجوب؟ | وسم planned/blocked أو إزالة الإعلان؛ لا ادعاء تنفيذ | توصية |
| 8 | LSP؟ | إما تشغيل binary end-to-end وإثباته أو إزالة ادعاء الدعم | توصية: تشغيله |
| 9 | إصدار اللغة؟ | تعريف شاهين/1 و/2 وسياسة migration قبل تغييرات breaking | يحتاج ratification |
| 10 | جودة diagnostics؟ | لا مواضع ملفقة؛ spans canonical؛ diagnostic correctness gate | توصية ملزمة |

هذه التوصيات لا تغيّر اللغة تلقائيًا؛ أي قرار يكسر التوافق أو يغير هوية المعرّفات يحتاج اعتمادًا معماريًا صريحًا.

## 7. معايير النجاح النهائية

- Compiler: لا silent lowering/drop، ولا فرق غير موثق بين CLI وIDE.
- Ownership: borrow records كاملة، drop paths صحيحة، negative controls فعالة، لا use-after-move أو double-free مقبول.
- Diagnostics: لا موضع ملفق؛ byte spans canonical وتحويل صحيح إلى UTF-16.
- IDE: cursor/RTL/selection/completion/diagnostics/run تعمل end-to-end.
- Language UX: طفل يستطيع التعلم دون نحو ملتبس؛ مطور محترف يستطيع بناء مشاريع متعددة الملفات؛ مهندس يستطيع فهم ABI/FFI والتوافق.
- AI: كل اقتراح قابل للتحقق، ولا إجراء يمر دون compiler validation.
- Reproducibility: manifest، toolchain، target، HEAD، test target، stdout/stderr محفوظة لكل جولة.

## 8. العمل الفوري

1. ترك suite65 تكمل دون تعديل source/test/config.
2. مقارنة SHA-256 manifest بعد الجولة مع manifest السابق.
3. استخراج الأحمر حسب اسم target والاختبار والسبب، وفصل ownership-adjacent عن غيره.
4. إصدار Closure Review لـB4: PASS أو HOLD وفق الأدلة.
5. بعد B4، فتح عقد Borrow Records فقط؛ لا تنفيذ قبل تثبيت invariant/evidence plan.
6. بالتوازي، فريق IDE يقدم تقريرًا منفصلًا عن cursor/RTL/coordinates/diagnostics دون لمس compiler ownership files.

## 9. حدود الصلاحية

التفويض يسمح لي بإدارة العمل وتنفيذ الشريحة المعتمدة ومراجعة الأدلة. لا أعتبره موافقة ضمنية على تغيير قواعد اللغة العامة أو التوافق أو ضمانات الأمان. أرفع القرار مع توصية وأثره، وأطلب اعتمادًا فقط عند وجود تغيير معماري غير قابل للعكس أو كسر توافق.

**الحكم الحالي:** B4 لديه دليل مركز قوي؛ suite65 الشاملة قيد التنفيذ. الملكية والأمان لا يزالان غير جاهزين للإنتاج.
