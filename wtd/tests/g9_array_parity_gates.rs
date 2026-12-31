use shahin::check;

#[test]
fn test_g9_1_array_literal_to_annotated_primitive() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<عدد> = [1, 2, 3];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Array literal to annotated primitive must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g9_2_array_literal_to_annotated_str() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<نص> = ["مرحبا", "بالعالم"];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Array literal to annotated string array must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g9_3_array_literal_elem_mismatch_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<عدد> = ["مرحبا", "بالعالم"];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(res.is_err(), "Array element type mismatch must be rejected");
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("عدم تطابق النوع") || e.contains("لا يتطابق")),
        "Expected type mismatch diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g9_4_array_empty_literal_binding() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<عدد> = [];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Empty array literal binding must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g9_5_array_nested_matrix_valid() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<مصفوفة<عدد>> = [[1, 2], [3, 4]];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Valid nested matrix literal must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g9_6_array_nested_matrix_invalid_rejected() {
    let src = r#"
    دالة فحص() -> عدد {
        متغير س: مصفوفة<مصفوفة<عدد>> = [["نص_خاطئ"]];
        ارجع 0;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_err(),
        "Invalid nested matrix literal must be rejected"
    );
    let errs = res.unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("عدم تطابق النوع") || e.contains("لا يتطابق")),
        "Expected nested type mismatch diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn test_g9_7_array_fn_param_passing() {
    let src = r#"
    دالة مجموع(م: مصفوفة<عدد>) -> عدد {
        ارجع 0;
    }
    دالة فحص() -> عدد {
        ارجع مجموع([1, 2, 3]);
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Passing array literal to function param must succeed: {:?}",
        res.err()
    );
}

#[test]
fn test_g9_8_array_fn_return_binding() {
    let src = r#"
    دالة اصنع() -> مصفوفة<عدد> {
        ارجع [1, 2, 3];
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "Returning array literal from function must succeed: {:?}",
        res.err()
    );
}
