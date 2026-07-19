#[test]
fn arabic_question_mark_is_not_alphabetic() {
    // U+061F ARABIC QUESTION MARK is punctuation (Po), not alphabetic
    let c = '؟';
    assert!(!c.is_alphabetic());
    assert!(c.is_ascii_punctuation() || !c.is_ascii());
}
