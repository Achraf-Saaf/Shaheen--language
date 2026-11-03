use shahin::certification::CertificationSuite;

mod golden_programs;

#[test]
fn certification_suite_loads() {
    let mut suite = CertificationSuite::new();
    let report = suite.certify("متغير س = 10", "smoke");
    let _ = report.overall;
}

#[test]
fn certification_golden_programs_no_ice() {
    let programs = golden_programs::load_golden_programs();
    let mut ice_count = 0;

    for program in programs {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _report = certify_source(program.source, program.id);
        }));
        if result.is_err() {
            ice_count += 1;
            eprintln!("ICE in {}: {:?}", program.id, result);
        }
    }

    assert_eq!(ice_count, 0, "{} golden programs caused ICEs", ice_count);
}

#[test]
fn certification_reproducers_no_ice() {
    let reproducers = load_reproducers();
    let mut ice_count = 0;

    for reproducer in reproducers {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _report = certify_source(reproducer.source, reproducer.id);
        }));
        if result.is_err() {
            ice_count += 1;
            eprintln!("ICE in reproducer {}: {:?}", reproducer.id, result);
        }
    }

    assert_eq!(ice_count, 0, "{} reproducers caused ICEs", ice_count);
}

#[test]
fn certification_differential_determinism() {
    let tests = load_differential_tests();
    let mut non_deterministic = Vec::new();

    for test in tests {
        let mut results_a = Vec::new();
        let mut results_b = Vec::new();

        for _ in 0..3 {
            let r1 = certify_source(test.source_a, &format!("{}-a-iter1", test.id));
            let r2 = certify_source(test.source_a, &format!("{}-a-iter2", test.id));
            results_a.push(r1.overall);
            results_b.push(r2.overall);
        }

        let a_deterministic = results_a.windows(2).all(|w| w[0] == w[1]);
        let b_deterministic = results_b.windows(2).all(|w| w[0] == w[1]);

        if !a_deterministic || !b_deterministic {
            non_deterministic.push(test.id);
        }
    }

    assert!(
        non_deterministic.is_empty(),
        "Non-deterministic differential tests: {:?}",
        non_deterministic
    );
}

#[test]
fn certification_unicode_no_ice() {
    let tests = load_unicode_tests();
    let mut ice_count = 0;

    for test in tests {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _report = certify_source(test.source, test.id);
        }));
        if result.is_err() {
            ice_count += 1;
            eprintln!(
                "ICE in unicode test {} [{}]: {:?}",
                test.id, test.charset, result
            );
        }
    }

    assert_eq!(ice_count, 0, "{} unicode tests caused ICEs", ice_count);
}

struct Reproducer {
    pub id: &'static str,
    pub bug_id: &'static str,
    pub source: &'static str,
    pub must_fail: bool,
}

struct DifferentialTest {
    pub id: &'static str,
    pub source_a: &'static str,
    pub source_b: &'static str,
    pub must_be_equivalent: bool,
}

struct UnicodeTest {
    pub id: &'static str,
    pub source: &'static str,
    pub charset: &'static str,
}

fn load_reproducers() -> Vec<Reproducer> {
    vec![
        Reproducer { id: "R-001", bug_id: "P0-stdlib", source: "متغير س = 10", must_fail: false },
        Reproducer { id: "R-002", bug_id: "P0-utf8", source: "دالة اختبار() { متغير س = \"مرحبا\" }", must_fail: false },
        Reproducer { id: "R-003", bug_id: "P0-lexer", source: "دالة اختبار() { مت变量 = 20 }", must_fail: true },
        Reproducer { id: "R-004", bug_id: "ICE-001", source: "دالة اختبار() { ارجع }", must_fail: false },
        Reproducer { id: "R-005", bug_id: "ICE-002", source: "ص ع { ح: عدد, ح: نص }", must_fail: true },
        Reproducer { id: "R-006", bug_id: "ICE-003", source: "دالة اختبار() { طابق س { _ => 1, _ => 2 } }", must_fail: true },
        Reproducer { id: "R-007", bug_id: "SEM-001", source: "دالة اختبار() { مت变量 س: عدد = \"مرحبا\" }", must_fail: true },
        Reproducer { id: "R-008", bug_id: "SEM-002", source: "دالة اختبار() { مت变量 س = 10\nس = \"مرحبا\" }", must_fail: true },
        Reproducer { id: "R-009", bug_id: "OWN-001", source: "دالة اختبار() { مت变量 س = String::new()\nاستخدم_بعد_النقل(س) }", must_fail: true },
        Reproducer { id: "R-010", bug_id: "OWN-002", source: "دالة اختبار() { مت变量 س = 10\nدالةborrow() -> &عدد { &س }\n{ مت变量 ص = borrow()\n} }", must_fail: true },
    ]
}

fn load_differential_tests() -> Vec<DifferentialTest> {
    vec![
        DifferentialTest {
            id: "D-001",
            source_a: "دالة جمع(س, ص) { ارجع س + ص }",
            source_b: "دالة جمع(س: عدد, ص: عدد) -> عدد { ارجع س + ص }",
            must_be_equivalent: true,
        },
        DifferentialTest {
            id: "D-002",
            source_a: "ص نقطة { س: عدد, ص: عدد }",
            source_b: "ص نقطة { س: عدد, ص: عدد }",
            must_be_equivalent: true,
        },
        DifferentialTest {
            id: "D-003",
            source_a: "نوع لون { احمر, اخضر }",
            source_b: "نوع لون { اخضر, احمر }",
            must_be_equivalent: true,
        },
        DifferentialTest {
            id: "D-004",
            source_a: "دالة اختبار() { مت变量 س = 5 + 3 }",
            source_b: "دالة اختبار() { مت变量 س = 8 }",
            must_be_equivalent: true,
        },
        DifferentialTest {
            id: "D-005",
            source_a: "دالة اختبار() { مت变量 س = 5 }",
            source_b: "دالة اختبار() { مت变量 س = 6 }",
            must_be_equivalent: false,
        },
    ]
}

fn load_unicode_tests() -> Vec<UnicodeTest> {
    vec![
        UnicodeTest {
            id: "U-001",
            source: "مت变量 س = \"مرحبا بالعالم\"",
            charset: "arabic",
        },
        UnicodeTest {
            id: "U-002",
            source: "مت变量 س = \"你好世界\"",
            charset: "cjk",
        },
        UnicodeTest {
            id: "U-003",
            source: "مت变量 س = \"Привет мир\"",
            charset: "cyrillic",
        },
        UnicodeTest {
            id: "U-004",
            source: "مت变量 س = \"🎉🎊🎈\"",
            charset: "emoji",
        },
        UnicodeTest {
            id: "U-005",
            source: "مت变量 س = \"αβγδε\"",
            charset: "greek",
        },
        UnicodeTest {
            id: "U-006",
            source: "مت变量 س = \"مرحبا + 你好 + Привет\"",
            charset: "mixed",
        },
        UnicodeTest {
            id: "U-007",
            source: "// تعليق بالعربية\nمت变量 س = 10",
            charset: "arabic_comments",
        },
        UnicodeTest {
            id: "U-008",
            source: "دالة اختبار() { اطبع(\"اختبار\") }",
            charset: "arabic_function",
        },
    ]
}

fn certify_source(source: &str, name: &str) -> shahin::certification::CertificationReport {
    let mut suite = CertificationSuite::new();
    suite.certify(source, name).clone()
}
