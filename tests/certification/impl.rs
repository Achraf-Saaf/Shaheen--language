use crate::certification::{
    AbiTest, DifferentialTest, DeterminismTest, GoldenProgram, Reproducer,
    SecurityTest, UnicodeTest,
};

impl CertificationSuite {
    fn load_golden_programs() -> Vec<GoldenProgram> {
        crate::certification::golden_programs::load_golden_programs()
    }
            GoldenProgram { id: "G-002", category: "basic", source: "متغير س = 10\nمتغير ص = 20", expected_ir_hash: None },
            GoldenProgram { id: "G-003", category: "basic", source: "دالة جمع(س, ص) { ارجع س + ص }", expected_ir_hash: None },
            GoldenProgram { id: "G-004", category: "basic", source: "دالة جمع(س, ص) { ارجع س + ص }\nدالة طرح(س, ص) { ارجع س - ص }", expected_ir_hash: None },
            GoldenProgram { id: "G-005", category: "basic", source: "دالة جمع(س: عدد, ص: عدد) -> عدد { ارجع س + ص }", expected_ir_hash: None },
            GoldenProgram { id: "G-006", category: "basic", source: "ص نتيجة { قيمة: عدد }\nمتغير ن = نتيجة { قيمة: 42 }", expected_ir_hash: None },
            GoldenProgram { id: "G-007", category: "basic", source: "نوع لون { احمر, اخضر, ازرق }\nمتغير ل = لون::احمر", expected_ir_hash: None },
            GoldenProgram { id: "G-008", category: "basic", source: "صفة قابل_للوصف { دالة وصف(ذات) كـ نص }\nتطبيق قابل_للوصف لـ عدد { دالة وصف(ذات) كـ نص { ارجع \"عدد\" } }", expected_ir_hash: None },
            GoldenProgram { id: "G-009", category: "basic", source: "دالة اختبار() { متغير س = 5\nإذا س > 0 { اطبع(\"موجب\") } وإلا { اطبع(\"سالب\") } }", expected_ir_hash: None },
            GoldenProgram { id: "G-010", category: "basic", source: "دالة اختبار() { طالما صحيح { ارجع 42 } }", expected_ir_hash: None },

            // ── Category 2: Control Flow ──────────────────────────────
            GoldenProgram { id: "G-011", category: "control_flow", source: "دالة اختبار() { إذا صح { ارجع 1 } وإلا { ارجع 0 } }", expected_ir_hash: None },
            GoldenProgram { id: "G-012", category: "control_flow", source: "دالة اختبار() { إذا خطأ { ارجع 1 } وإلا إذا صح { ارجع 2 } وإلا { ارجع 3 } }", expected_ir_hash: None },
            GoldenProgram { id: "G-013", category: "control_flow", source: "دالة اختبار() { طالما س < 10 { س = س + 1 } ارجع س }", expected_ir_hash: None },
            GoldenProgram { id: "G-014", category: "control_flow", source: "دالة اختبار() { لكل i في 0..10 { اطبع(i) } }", expected_ir_hash: None },
            GoldenProgram { id: "G-015", category: "control_flow", source: "دالة اختبار() { ارجع إذا صح { 1 } وإلا { 0 } }", expected_ir_hash: None },
            GoldenProgram { id: "G-016", category: "control_flow", source: "دالة اختبار() { لكي ت في [1, 2, 3] { اطبع(ت) } }", expected_ir_hash: None },
            GoldenProgram { id: "G-017", category: "control_flow", source: "دالة اختبار() { أوقف_التكرار() }", expected_ir_hash: None },
            GoldenProgram { id: "G-018", category: "control_flow", source: "دالة اختبار() { أوقف_التكرار_إذا(صح) }", expected_ir_hash: None },

            // ── Category 3: Structs ──────────────────────────────────
            GoldenProgram { id: "G-019", category: "structs", source: "ص نقطة { س: عدد, ص: عدد }\nدالة إنشاء() -> نقطة { ارجع نقطة { س: 0, ص: 0 } }", expected_ir_hash: None },
            GoldenProgram { id: "G-020", category: "structs", source: "ص شخص { اسم: نص, عمر: عدد }\nدالة إنشاء_شخص(اسم: نص, عمر: عدد) -> شخص { ارجع شخص { اسم, عمر } }", expected_ir_hash: None },
            GoldenProgram { id: "G-021", category: "structs", source: "ص عقدة<T> { قيمة: T, التالي: عقدة<T>? }", expected_ir_hash: None },
            GoldenProgram { id: "G-022", category: "structs", source: "ص صندوق<T> { محتوى: T }\nتطبيق صندوق<T> { دالة محتوى(ذات) -> T { ارجع ذات.محتوى } }", expected_ir_hash: None },
            GoldenProgram { id: "G-023", category: "structs", source: "ص مستطيل { عرض: عدد, ارتفاع: عدد }\nدالة مساحة(ذات) -> عدد { ارجع ذات.عرض * ذات.ارتفاع }", expected_ir_hash: None },

            // ── Category 4: Enums ────────────────────────────────────
            GoldenProgram { id: "G-024", category: "enums", source: "نوع لون { احمر, اخضر, ازرق }\nدالة اسم_اللون(ل: لون) -> نص { طابق ل { احمر => \"أحمر\", اخضر => \"أخضر\", ازرق => \"أزرق\" } }", expected_ir_hash: None },
            GoldenProgram { id: "G-025", category: "enums", source: "نوع نتيجة<T> { نجاح(T), فشل(نص) }", expected_ir_hash: None },
            GoldenProgram { id: "G-026", category: "enums", source: "نوع قائمة<T> { فارغ, عنصر(T, Box<قائمة<T>>) }", expected_ir_hash: None },
            GoldenProgram { id: "G-027", category: "enums", source: "نوع خيار<T> { بعض(T), لا_شيء }", expected_ir_hash: None },

            // ── Category 5: Traits ───────────────────────────────────
            GoldenProgram { id: "G-028", category: "traits", source: "صفة قابل_للوصف { دالة وصف(ذات) كـ نص }\nتطبيق قابل_للوصف لـ عدد { دالة وصف(ذات) كـ نص { ارجع \"عدد\" } }", expected_ir_hash: None },
            GoldenProgram { id: "G-029", category: "traits", source: "صفة قابل_للضرب { دالة ضرب(ذات, آخر: ذات) -> ذات }\nتطبيق قابل_للضرب لـ عدد { دالة ضرب(ذات, آخر: ذات) -> ذات { ارجع ذات * آخر } }", expected_ir_hash: None },
            GoldenProgram { id: "G-030", category: "traits", source: "صفة قابل_للطباعة { دالة اطبع(ذات) }\nتطبيق قابل_للطباعة لـ نص { دالة اطبع(ذات) { اطبع(ذات) } }", expected_ir_hash: None },

            // ── Category 6: Generics ────────────────────────────────
            GoldenProgram { id: "G-031", category: "generics", source: "دالة هوية<T>(قيمة: T) -> T { ارجع قيمة }", expected_ir_hash: None },
            GoldenProgram { id: "G-032", category: "generics", source: "دالة هوية<T>(قيمة: T) -> T { ارجع قيمة }\nمتغير أ = هوية(42)\nمتغير ب = هوية(\"مرحبا\")", expected_ir_hash: None },
            GoldenProgram { id: "G-033", category: "generics", source: "دالة أول<T, U>(زوج: (T, U)) -> T { ارجع زوج.0 }", expected_ir_hash: None },
            GoldenProgram { id: "G-034", category: "generics", source: "ص صندوق<T> { قيمة: T }\nدالة إنشاء<T>(قيمة: T) -> صندوق<T> { ارجع صندوق { قيمة } }", expected_ir_hash: None },
            GoldenProgram { id: "G-035", category: "generics", source: "دالة أكبر<T: قابل_للمقارنة>(أ: T, ب: T) -> T { إذا أ > ب { ارجع أ } وإلا { ارجع ب } }", expected_ir_hash: None },

            // ── Category 7: Closures ────────────────────────────────
            GoldenProgram { id: "G-036", category: "closures", source: "دالة اختبار() { دالة جمع = |س, ص| س + ص\nارجع جمع(2, 3) }", expected_ir_hash: None },
            GoldenProgram { id: "G-037", category: "closures", source: "دالة اختبار() { دالة ضاعف = |س| س * 2\nارجع ضاعف(5) }", expected_ir_hash: None },
            GoldenProgram { id: "G-038", category: "closures", source: "دالة اختبار() { دالة عداد = { متغير س = 0\nدالة داخلية() -> عدد { س = س + 1\nارجع س } }\nارجع داخلية()() }", expected_ir_hash: None },

            // ── Category 8: Ownership ───────────────────────────────
            GoldenProgram { id: "G-039", category: "ownership", source: "دالة اختبار() { متغير س = String::new(\"مرحبا\")\nمتغير ص = س\nاطبع(ص) }", expected_ir_hash: None },
            GoldenProgram { id: "G-040", category: "ownership", source: "دالة اختبار() { متغير س = 42\nدالة استخدام(ق: عدد) { اطبع(ق) }\nاستخدام(س)\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-041", category: "ownership", source: "دالة اختبار() { متغير س = String::new(\"مرحبا\")\nدالة استخدام(ق: &str) { اطبع(ق) }\nاستخدام(&س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-042", category: "ownership", source: "دالة اختبار() { متغير س = String::new(\"مرحبا\")\nدالة استخدام(ق: &mut str) { ق.push_str(\" عالم\") }\nاستخدام(&mut س) }", expected_ir_hash: None },

            // ── Category 9: Pattern Matching ────────────────────────
            GoldenProgram { id: "G-043", category: "patterns", source: "نوع لون { احمر, اخضر, ازرق }\nدالة اسم(ل: لون) -> نص { طابق ل { احمر => \"أحمر\", اخضر => \"أخضر\", ازرق => \"أزرق\" } }", expected_ir_hash: None },
            GoldenProgram { id: "G-044", category: "patterns", source: "نوع نتيجة<T> { نجاح(T), فشل(نص) }\nدالة معالجة(ر: نتيجة<عدد>) -> نص { طابق ر { نجاح(ق) => format!(\"نجاح: {}\", ق), فشل(س) => format!(\"فشل: {}\", س) } }", expected_ir_hash: None },
            GoldenProgram { id: "G-045", category: "patterns", source: "دالة اختبار() { متغير ز = (1, 2, 3)\nطابق ز { (أ, ب, ج) => اطبع(format!(\"{}, {}, {}\", أ, ب, ج)) } }", expected_ir_hash: None },

            // ── Category 10: Error Handling ─────────────────────────
            GoldenProgram { id: "G-046", category: "error_handling", source: "دالة قسمة(س: عدد, ص: عدد) -> نتيجة<عدد, نص> { إذا ص == 0 { ارجع فشل(\"قسمة على صفر\") } وإلا { ارجع نجاح(س / ص) } }", expected_ir_hash: None },
            GoldenProgram { id: "G-047", category: "error_handling", source: "دالة اختبار() { محاولة { division_by_zero()؟ } خطأ(e) { اطبع(e) } }", expected_ir_hash: None },

            // ── Category 11: Modules ────────────────────────────────
            GoldenProgram { id: "G-048", category: "modules", source: "استورد رياضيات؛\nدالة اختبار() { اطبع(رياضيات::جذر(16)) }", expected_ir_hash: None },
            GoldenProgram { id: "G-049", category: "modules", source: "استورد نص::{سلسلة, ت formatter}؛", expected_ir_hash: None },

            // ── Category 12: Advanced Types ─────────────────────────
            GoldenProgram { id: "G-050", category: "advanced_types", source: "دالة اختبار() { متغير س: &عدد = &42\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-051", category: "advanced_types", source: "دالة اختبار() { متغير س: &متحرك عدد = &mut 42\n*س = 100\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-052", category: "advanced_types", source: "دالة اختبار() { متغير ق: [عدد; 3] = [1, 2, 3]\nاطبع(ق[0]) }", expected_ir_hash: None },
            GoldenProgram { id: "G-053", category: "advanced_types", source: "دالة اختبار() { متغير س: [عدد] = vec![1, 2, 3]\nاطبع(س.طول()) }", expected_ir_hash: None },

            // ── Category 13: Async ──────────────────────────────────
            GoldenProgram { id: "G-054", category: "async", source: "دالة غير_متزامنة جلب() -> نص { انتظر_جلب(\"https://example.com\")؟ }\nدالة اختبار() { محاولة { اطبع(جلب()؟انتظر()) } خطأ(e) { اطبع(e) } }", expected_ir_hash: None },
            GoldenProgram { id: "G-055", category: "async", source: "دالة غير_متزامنة معالجة_بيانات(د: البيانات) -> نتيجة<نص, نص> { محاولة { ارجع نجاح(د.معالجة()؟انتظر()) } خطأ(e) { ارجع فشل(e) } }", expected_ir_hash: None },

            // ── Category 14: FFI ────────────────────────────────────
            GoldenProgram { id: "G-056", category: "ffi", source: "خارجي { دالة strlen(س: *const حرف) -> عدد }\nدالة طول_السلسلة(س: نص) -> عدد { strlen(س.ك_عنوان()) }", expected_ir_hash: None },
            GoldenProgram { id: "G-057", category: "ffi", source: "خارجي { دالة malloc(حجم: عدد) -> *mut خلاء }\nدالة تخصيص(حجم: عدد) -> *mut خلاء { malloc(حجم) }", expected_ir_hash: None },

            // ── Category 15: Constants ──────────────────────────────
            GoldenProgram { id: "G-058", category: "constants", source: "ثابت PI = 3.141592653589793\nثابت worlds = \"مرحبا بالعالم\"\nدالة اختبار() { اطبع(PI) }", expected_ir_hash: None },
            GoldenProgram { id: "G-059", category: "constants", source: "ثابت MAX: عدد = 100\nثابت MIN: عدد = 0\nدالة نطاق() -> (عدد, عدد) { ارجع (MIN, MAX) }", expected_ir_hash: None },

            // ── Category 16: Comments and Formatting ────────────────
            GoldenProgram { id: "G-060", category: "comments", source: "// هذا تعليق\n/* تعليق\n   متعدد\n   الأسطر */\nمتغير س = 10  // تعليق", expected_ir_hash: None },

            // ── Category 17: String Operations ──────────────────────
            GoldenProgram { id: "G-061", category: "strings", source: "دالة اختبار() { متغير س = \"مرحبا\"\nس.push_str(\" بالعالم\")\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-062", category: "strings", source: "دالة اختبار() { متغير س = String::from(\"مرحبا\")\nلل حرف في س.chars() { اطبع(حرف) } }", expected_ir_hash: None },

            // ── Category 18: Advanced Generics ──────────────────────
            GoldenProgram { id: "G-063", category: "generics_advanced", source: "دالة طباعة<T: قابل_للطباعة>(قيمة: T) { اطبع(قيمة) }\nطباعة(42)\nطباعة(\"مرحبا\")", expected_ir_hash: None },
            GoldenProgram { id: "G-064", category: "generics_advanced", source: "دالة ترتيب<T: قابل_للمقارنة>(قائمة: &[T]) -> Vec<&T> { ... }", expected_ir_hash: None },

            // ── Category 19: Advanced Traits ────────────────────────
            GoldenProgram { id: "G-065", category: "traits_advanced", source: "صفة قابل_للإضافة<T> { دالة جمع(ذات, آخر: T) -> T }\nتطبيق قابل_للإضافة لـ عدد { دالة جمع(ذات, آخر: عدد) -> عدد { ارجع ذات + آخر } }", expected_ir_hash: None },
            GoldenProgram { id: "G-066", category: "traits_advanced", source: "صفة قابل_للوصف { دالة وصف(ذات) كـ نص { ارجع \"وصف\" } }\nصفة قابل_للطباعة: قابل_للوصف { دالة اطبع(ذات) { اطبع(ذات.وصف()) } }", expected_ir_hash: None },

            // ── Category 20: Lifetime Annotations ───────────────────
            GoldenProgram { id: "G-067", category: "lifetimes", source: "دالة أطول<'أ, 'ب>(أ: &'أ عدد, ب: &'ب عدد) -> &'أ عدد { أ }", expected_ir_hash: None },
            GoldenProgram { id: "G-068", category: "lifetimes", source: "struct حاصل_الإشارة<'أ> { مرجع: &'أ عدد }", expected_ir_hash: None },

            // ── Category 21-100: More basic programs (placeholder) ──
            GoldenProgram { id: "G-069", category: "basic", source: "دالة اختبار() { متغير س = 5 + 3 * 2\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-070", category: "basic", source: "دالة اختبار() { متغير س = (5 + 3) * 2\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-071", category: "basic", source: "دالة اختبار() { متغير س = -5\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-072", category: "basic", source: "دالة اختبار() { متغير س = !صح\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-073", category: "basic", source: "دالة اختبار() { متغير س = 10 > 5\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-074", category: "basic", source: "دالة اختبار() { متغير س = 10 == 10\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-075", category: "basic", source: "دالة اختبار() { متغير س = 10 != 5\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-076", category: "basic", source: "دالة اختبار() { متغير س = 5 + 3\nس = س + 2\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-077", category: "basic", source: "دالة اختبار() { متغير س = 5\n{ متغير ص = 10\nاطبع(ص) }\nاطبع(س) }", expected_ir_hash: None },
            GoldenProgram { id: "G-078", category: "basic", source: "دالة اختبار() { متغير س = 5\nإذا س > 0 { اطبع(\"موجب\") } وإلا إذا س < 0 { اطبع(\"سالب\") } وإلا { اطبع(\"صفر\") } }", expected_ir_hash: None },

            // Placeholder for remaining 422 programs
            // These would be generated programmatically in a real implementation
        ]
    }

    fn load_reproducers() -> Vec<Reproducer> {
        vec![
            Reproducer { id: "R-001", bug_id: "P0-stdlib", source: "متغير س = 10", must_fail: false },
            Reproducer { id: "R-002", bug_id: "P0-utf8", source: "دالة اختبار() { متغير س = \"مرحبا\" }", must_fail: false },
            Reproducer { id: "R-003", bug_id: "P0-lexer", source: "دالة اختبار() { متغير س = 10\nمت变量 = 20 }", must_fail: true },
            Reproducer { id: "R-004", bug_id: "ICE-001", source: "دالة اختبار() { ارجع }", must_fail: false },
            Reproducer { id: "R-005", bug_id: "ICE-002", source: "ص ع { ح: عدد, ح: نص }", must_fail: true },
            Reproducer { id: "R-006", bug_id: "ICE-003", source: "دالة اختبار() { طابق س { _ => 1, _ => 2 } }", must_fail: true },
            Reproducer { id: "R-007", bug_id: "SEM-001", source: "دالة اختبار() { متغير س: عدد = \"مرحبا\" }", must_fail: true },
            Reproducer { id: "R-008", bug_id: "SEM-002", source: "دالة اختبار() { متغير س = 10\nس = \"مرحبا\" }", must_fail: true },
            Reproducer { id: "R-009", bug_id: "OWN-001", source: "دالة اختبار() { متغير س = String::new()\nاستخدم_بعد_النقل(س) }", must_fail: true },
            Reproducer { id: "R-010", bug_id: "OWN-002", source: "دالة اختبار() { متغير س = 10\nدالةborrow() -> &عدد { &س }\n{ متغير ص = borrow()\n} اطبع(س) }", must_fail: true },
        ]
    }

    fn load_differential_tests() -> Vec<DifferentialTest> {
        vec![
            DifferentialTest { id: "D-001", source_a: "دالة جمع(س, ص) { ارجع س + ص }", source_b: "دالة جمع(س: عدد, ص: عدد) -> عدد { ارجع س + ص }", must_be_equivalent: true },
            DifferentialTest { id: "D-002", source_a: "ص نقطة { س: عدد, ص: عدد }", source_b: "ص نقطة { س: عدد, ص: عدد }", must_be_equivalent: true },
            DifferentialTest { id: "D-003", source_a: "نوع لون { احمر, اخضر }", source_b: "نوع لون { اخضر, احمر }", must_be_equivalent: true },
            DifferentialTest { id: "D-004", source_a: "دالة اختبار() { متغير س = 5 + 3 }", source_b: "دالة اختبار() { مت变量 س = 8 }", must_be_equivalent: true },
            DifferentialTest { id: "D-005", source_a: "دالة اختبار() { متغير س = 5 }", source_b: "دالة اختبار() { متغير س = 6 }", must_be_equivalent: false },
        ]
    }

    fn load_abi_tests() -> Vec<AbiTest> {
        vec![
            AbiTest { id: "A-001", source: "دالة اختبار() -> عدد { ارجع 42 }", check: "return_value" },
            AbiTest { id: "A-002", source: "دالة اختبار(س: عدد, ص: عدد) { }", check: "argument_passing" },
            AbiTest { id: "A-003", source: "ص نقطة { س: عدد, ص: عدد }\nدالة اختبار() -> نقطة { ارجع نقطة { س: 1, ص: 2 } }", check: "struct_return" },
            AbiTest { id: "A-004", source: "دالة اختبار() -> خلاء { }", check: "void_return" },
            AbiTest { id: "A-005", source: "دالة اختبار(ق: نص) { }", check: "string_argument" },
        ]
    }

    fn load_unicode_tests() -> Vec<UnicodeTest> {
        vec![
            UnicodeTest { id: "U-001", source: "متغير س = \"مرحبا بالعالم\"", charset: "arabic" },
            UnicodeTest { id: "U-002", source: "متغير س = \"你好世界\"", charset: "cjk" },
            UnicodeTest { id: "U-003", source: "متغير س = \"Привет мир\"", charset: "cyrillic" },
            UnicodeTest { id: "U-004", source: "متغير س = \"🎉🎊🎈\"", charset: "emoji" },
            UnicodeTest { id: "U-005", source: "متغير س = \"αβγδε\"", charset: "greek" },
            UnicodeTest { id: "U-006", source: "متغير س = \"مرحبا + 你好 + Привет\"", charset: "mixed" },
            UnicodeTest { id: "U-007", source: "// تعليق بالعربية\nمتغير س = 10", charset: "arabic_comments" },
            UnicodeTest { id: "U-008", source: "دالة اختبار() { اطبع(\"اختبار\") }", charset: "arabic_function" },
        ]
    }

    fn load_determinism_tests() -> Vec<DeterminismTest> {
        vec![
            DeterminismTest { id: "DT-001", source: "دالة اختبار() { متغير س = 5 + 3\nاطبع(س) }", runs: 10 },
            DeterminismTest { id: "DT-002", source: "دالة اختبار() { لكل i في 0..100 { اطبع(i) } }", runs: 10 },
            DeterminismTest { id: "DT-003", source: "دالة اختبار() { متغير س = String::new()\nلكي _ في 0..10 { س.push_str(\"أ\") }\nاطبع(س) }", runs: 10 },
            DeterminismTest { id: "DT-004", source: "دالة اختبار() { متغير س = 42\nدالة حساب() -> عدد { س = س + 1\nارجع س }\nحساب()\nحساب()\nحساب() }", runs: 10 },
            DeterminismTest { id: "DT-005", source: "دالة اختبار() { متغير س = Box::new(42)\n*س = 100\nاطبع(*س) }", runs: 10 },
        ]
    }

    fn load_security_tests() -> Vec<SecurityTest> {
        vec![
            SecurityTest { id: "S-001", source: "دالة اختبار() { متغير س = 10\n{ متغير س = 20 } اطبع(س) }", violation: "shadowing_escape" },
            SecurityTest { id: "S-002", source: "دالة اختبار() { متغير س = 10\n{ متغير ص = &س\n} اطبع(س) }", violation: "borrow_escape" },
            SecurityTest { id: "S-003", source: "دالة اختبار() { متغير س = 10\nدالةborrow() -> &عدد { &س }\n{ مت变量 ص = borrow()\n} }", violation: "lifetime_escape" },
            SecurityTest { id: "S-004", source: "خارجي { دالة strlen(س: *const حرف) -> عدد }\nدالة اختبار() { strlen(0 as *const حرف) }", violation: "null_pointer" },
            SecurityTest { id: "S-005", source: "دالة اختبار() { خارجي { دالة malloc(حجم: عدد) -> *mut خلاء }\nlet p = malloc(0) }", violation: "unbounded_allocation" },
        ]
    }
}
