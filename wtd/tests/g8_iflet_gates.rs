use shahin::check;

#[test]
fn test_g8_1_optional_narrowing() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير خ = بعض(10);
        اذا دع س = خ {
            متغير ص: عدد = س;
            ارجع ص;
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Optional narrowing in if-let must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g8_2_result_narrowing() {
    let src = r#"
    دالة فحص() -> نص {
        متغير ر = نجاح("مرحبا");
        اذا دع س = ر {
            متغير ص: نص = س;
            ارجع ص;
        } والا {
            ارجع "فشل";
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Result narrowing in if-let must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g8_3_use_after_block_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير خ = بعض(10);
        اذا دع س = خ {
            متغير ص = س;
        };
        // س must not be visible here
        ارجع س + 1;
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Use of if-let binding after block must fail");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("متغير غير معرّف") || e.contains("غير معرّف")),
        "Expected undefined variable error, got: {:?}",
        errs
    );
}

#[test]
fn test_g8_4_use_in_else_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير خ = بعض(10);
        اذا دع س = خ {
            ارجع س;
        } والا {
            // س must not be visible in else
            ارجع س + 1;
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_err(),
        "Use of if-let binding in else block must fail"
    );
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("متغير غير معرّف") || e.contains("غير معرّف")),
        "Expected undefined variable error, got: {:?}",
        errs
    );
}

#[test]
fn test_g8_5_invalid_non_composite_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير ن = 42;
        اذا دع س = ن {
            ارجع س;
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "if-let on non-composite type must fail");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("يتطلب نوع خيار") || e.contains("غير صالحة") || e.contains("خطأ")),
        "Expected non-composite diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g8_6_nested_isolation() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير خ = بعض(بعض(42));
        اذا دع طبقة_أولى = خ {
            اذا دع طبقة_ثانية = طبقة_أولى {
                ارجع طبقة_ثانية;
            } والا {
                ارجع 0;
            }
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(res.is_ok(), "Nested if-let must succeed: {:?}", res.err());
}

#[test]
fn test_g8_7_shadowing() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س = "أصل";
        اذا دع س = بعض(5) {
            // Shadowed as number
            متغير ص: عدد = س;
            ارجع ص;
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Shadowing in if-let must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g8_8_result_nested_in_optional() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير خ: خيار<نتيجه<عدد، نص>> = بعض(نجاح(100));
        اذا دع ر = خ {
            اذا دع ن = ر {
                متغير ك: عدد = ن;
                ارجع ك;
            } والا {
                ارجع 0;
            }
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Result nested in Optional must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g8_9_optional_nested_in_result() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير ر: نتيجه<خيار<عدد>، نص> = نجاح(بعض(200));
        اذا دع خ = ر {
            اذا دع ن = خ {
                متغير ك: عدد = ن;
                ارجع ك;
            } والا {
                ارجع 0;
            }
        } والا {
            ارجع 0;
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Optional nested in Result must succeed: {:?}",
        res.err()
    );
}
