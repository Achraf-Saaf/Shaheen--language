use shahin::check;

#[test]
fn check_accepts_valid_shahin_function() {
    let code = r#"
دالة الرئيسيه() -> عدد {
    أرجع 0
}
"#;
    assert!(check(code).is_ok());
}

#[test]
fn check_rejects_invalid_shahin_function() {
    let code = r#"
دالة الرئيسيه() -> عدد {
    أرجع "ليس عددا"
}
"#;
    assert!(check(code).is_err());
}
