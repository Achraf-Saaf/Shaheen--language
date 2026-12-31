use shahin::check;

#[test]
fn test_g6_variant_does_not_exist() {
    let src = r#"
    نوع خيار { أ ب }
    دالة فحص(خ: خيار) {
        طابق خ {
            خيار::ج => 1،
            _ => 2
        }
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Must fail when variant does not exist");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("لم يُعثر على المتغير") || e.contains("غير موجود")),
        "Expected missing variant diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g6_payload_arity_mismatch() {
    let src = r#"
    نوع شكل { دائرة(عدد) نقطة }
    دالة فحص(ش: شكل) {
        طابق ش {
            شكل::دائرة(س، ص) => 1،
            شكل::نقطة(س) => 2،
            _ => 3
        }
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Must fail on arity mismatch");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("1") && e.contains("2") && e.contains("حقول")),
        "Expected arity 1 vs 2 error, got: {:?}",
        errs
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("0") && e.contains("1") && e.contains("حقول")),
        "Expected arity 0 vs 1 error, got: {:?}",
        errs
    );
}

#[test]
fn test_g6_non_enum_matched_with_enum_pattern() {
    let src = r#"
    دالة فحص(س: عدد) {
        طابق س {
            شكل::دائرة(ن) => 1،
            _ => 2
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_err(),
        "Must fail matching non-enum with enum pattern"
    );
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("غير صالح لهذا النوع لأنه ليس تعدادًا")),
        "Expected non-enum diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g6_invalid_binding_does_not_leak_typevar_or_pollute_scope() {
    let src = r#"
    نوع خيار { أ ب }
    دالة فحص(خ: خيار) -> عدد {
        طابق خ {
            خيار::غير_موجود(س) => {
                س + 1
            }،
            _ => 0
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_err(),
        "Must fail when matching non-existent variant with binding"
    );
    let errs = res.unwrap_err();
    assert!(
        errs.iter().any(|e| e.contains("لم يُعثر على المتغير")),
        "Expected missing variant diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g6_valid_patterns_narrow_bindings() {
    let src = r#"
    نوع شكل { دائرة(عدد) نقطة }
    دالة فحص(ش: شكل) -> عدد {
        طابق ش {
            شكل::دائرة(نصف_القطر) => {
                متغير س: عدد = نصف_القطر;
                س
            }،
            شكل::نقطة => 0
        }
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Valid pattern matching must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g6_arm_scope_isolation_with_narrowed_bindings() {
    let src = r#"
    نوع شكل { دائرة(عدد) نقطة }
    دالة فحص(ش: شكل) -> عدد {
        طابق ش {
            شكل::دائرة(نصف_القطر) => {
                نصف_القطر
            }،
            شكل::نقطة => 0
        };
        // نصف_القطر must not be accessible here
        نصف_القطر
    }
    "#;
    let res = check(src);
    assert!(
        res.is_err(),
        "Binding must not be accessible outside match arm"
    );
}
