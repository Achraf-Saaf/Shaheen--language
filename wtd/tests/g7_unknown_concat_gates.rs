use shahin::check;

#[test]
fn test_g7_mixed_concat_num_plus_str_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س = 10;
        س = س + "نص";
        ارجع س
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Number + String must be rejected");
    let errs = res.unwrap_err();
    assert!(
        errs.iter().any(|e| e.contains("العملية '+' غير صالحة")),
        "Expected invalid '+' operator diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g7_mixed_concat_str_plus_num_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س = 10;
        س = "نص" + س;
        ارجع س
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "String + Number must be rejected");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("العملية '+' غير صالحة") || e.contains("عدم تطابق النوع")),
        "Expected invalid '+' diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g7_mixed_concat_char_plus_str_rejected() {
    let src = r#"
    دالة فحص(ح: حرف) {
        متغير س = ح + "بجد";
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Char + String must be rejected");
    let errs = res.unwrap_err();
    assert!(
        errs.iter().any(|e| e.contains("العملية '+' غير صالحة")),
        "Expected invalid '+' diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g7_mixed_concat_str_plus_char_rejected() {
    let src = r#"
    دالة فحص(ح: حرف) {
        متغير س = "بجد" + ح;
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "String + Char must be rejected");
    let errs = res.unwrap_err();
    assert!(
        errs.iter().any(|e| e.contains("العملية '+' غير صالحة")),
        "Expected invalid '+' diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g7_mixed_concat_in_return_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        ارجع 5 + "مرحبا"
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Mixed concat in return must be rejected");
}

#[test]
fn test_g7_mixed_concat_in_param_rejected() {
    let src = r#"
    دالة احسب(س: عدد) -> عدد { ارجع س }
    دالة فحص() -> عدد {
        ارجع احسب(5 + "مرحبا")
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Mixed concat in argument must be rejected");
}

#[test]
fn test_g7_pure_string_concat_accepted() {
    let src = r#"
    دالة فحص() -> نص {
        متغير أ = "مرحبا ";
        متغير ب = "بالعالم";
        متغير ج = أ + ب;
        ارجع ج
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Pure String + String concat must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g7_numeric_arithmetic_unchanged() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير أ = 10;
        متغير ب = 20;
        متغير ج = أ + ب;
        ارجع ج
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Numeric addition must succeed: {:?}",
        res.err()
    );
}
