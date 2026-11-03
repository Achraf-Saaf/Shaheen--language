//! E3-G3 (F03-1) pattern-binding scope lifecycle: assertion-based closure suite
//! for the director's contract. Runs `shahin::check` (arena = decision authority).
//!
//! Proves the match-arm scope path (semantic_arena.rs `visit_conditional_expression`,
//! ConditionalBranchKind::Pattern):
//!   arm → push_scope → declare pattern bindings → narrow → body → pop_scope
//!
//! Matrix:
//!   * single binding: visible INSIDE arm, INVISIBLE after the match
//!   * multiple bindings (enum tuple payload): both visible in arm, both gone after
//!   * arm-to-arm isolation (arm A's binding never visible in arm B)
//!   * nested match: inner binding visible in inner arm only
//!   * loop-in-arm / match-in-loop: binding still dies at arm/end scope
//!   * type narrowing PRESERVED (correct annot accepted, wrong annot rejected in-arm)
//!   * no TypeVar escape: an escaped polymorphic binding is now `متغير غير معرّف`
//!   * non-pattern arms / switch / exhaustiveness behavior untouched (E4 green)

const SIGN: &str = "e3_g3_f03";

const FN_OK: &str = "دالة main() -> عدد {";
const FN_END: &str = " ارجع 0 }";

fn ok(src: &str) {
    assert!(
        shahin::check(src).is_ok(),
        "[{}] expected ACCEPT but got REJECT:\n{}",
        SIGN,
        src
    );
}

fn reject(src: &str) {
    assert!(
        shahin::check(src).is_err(),
        "[{}] expected REJECT but got ACCEPT:\n{}",
        SIGN,
        src
    );
}

#[test]
fn single_binding_lifecycle() {
    // visible inside arm
    ok(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ اطبع(ص) }} لا_شئ => {{ اطبع(0) }} }};{FN_END}"
    ));
    // invisible after the match (was ACCEPT — escaped TypeVar; now REJECT)
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ اطبع(1) }} لا_شئ => {{}} }}; اطبع(ص);{FN_END}"
    ));
}

#[test]
fn multiple_bindings_lifecycle() {
    // two payload bindings, both usable inside the arm
    ok("نوع مزدوج { زوج(عدد, عدد) } دالة main() -> عدد { متغير م = مزدوج::زوج(3, 4); طابق م { مزدوج::زوج(س, ص) => { اطبع(س + ص) } }; ارجع 0 }");
    // both bindings invisible after the match
    reject("نوع مزدوج { زوج(عدد, عدد) } دالة main() -> عدد { متغير م = مزدوج::زوج(3, 4); طابق م { مزدوج::زوج(س, ص) => { اطبع(1) } }; اطبع(س); ارجع 0 }");
    reject("نوع مزدوج { زوج(عدد, عدد) } دالة main() -> عدد { متغير م = مزدوج::زوج(3, 4); طابق م { مزدوج::زوج(س, ص) => { اطبع(1) } }; اطبع(ص); ارجع 0 }");
}

#[test]
fn arm_to_arm_isolation() {
    // arm B must not see arm A's binding (was ACCEPT — leak; now REJECT)
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ اطبع(1) }} لا_شئ => {{ اطبع(ص) }} }};{FN_END}"
    ));
    // reverse direction: `ق` bound only in the نجاح arm must not reach the فشل arm
    reject("نوع نتيجة { نجاح(عدد), فشل(نص) } دالة معالجة(ر: نتيجة) -> عدد { طابق ر { نتيجة::نجاح(ق) => { اطبع(1) } نتيجة::فشل(س) => { اطبع(ق) } } }");
}

#[test]
fn nested_match_scope() {
    // inner binding usable inside the inner arm
    ok(&format!(
        "{FN_OK} متغير ن = بعض(42); متغير م = بعض(7); طابق ن {{ بعض(ص) => {{ طابق م {{ بعض(ق) => {{ اطبع(ص + ق) }} لا_شئ => {{}} }} }} لا_شئ => {{}} }};{FN_END}"
    ));
    // inner binding invisible after everything (independent of depth)
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); متغير م = بعض(7); طابق ن {{ بعض(ص) => {{ طابق م {{ بعض(ق) => {{ اطبع(1) }} لا_شئ => {{}} }} }} لا_شئ => {{}} }}; اطبع(ق);{FN_END}"
    ));
}

#[test]
fn loop_interplay() {
    // match inside loop: binding dies at the arm, invisible after the loop
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); طالما (صحيح) {{ طابق ن {{ بعض(ص) => {{ اكسر }} لا_شئ => {{}} }}; اكسر }}; اطبع(ص);{FN_END}"
    ));
    // loop inside arm: binding usable in arm-loop, invisible after match
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ متغير ع = 0; طالما (ع < ص) {{ ع = ع + 1 }} }} لا_شئ => {{}} }}; اطبع(ص);{FN_END}"
    ));
}

#[test]
fn narrowing_preserved_within_arm() {
    // payload is عدد: binding stays narrowed inside the arm — annotating نص must reject
    // (numeric-family interchangeability keeps عدد/عائم lenient, but نص is a hard mismatch)
    reject(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ متغير ش: نص = ص }} لا_شئ => {{}} }};{FN_END}"
    ));
    // payload عدد: annotating عدد passes — narrowing not lost by the scope change
    ok(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ متغير ش: عدد = ص }} لا_شئ => {{}} }};{FN_END}"
    ));
    // float payload into numeric annotation stays lenient (same policy as G2)
    ok(&format!(
        "{FN_OK} متغير ن = بعض(1.5); طابق ن {{ بعض(ص) => {{ متغير ش: عدد = ص }} لا_شئ => {{}} }};{FN_END}"
    ));
}

#[test]
fn no_typevar_escape() {
    // escaped binding must NOT be usable polymorphically (was ACCEPT with `س * 2`)
    reject(&format!(
        "{FN_OK} متغير ن = بعض(\"abc\"); طابق ن {{ بعض(س) => {{}} لا_شئ => {{}} }}; اطبع(س * 2);{FN_END}"
    ));
    // ...and not usable as a plain expression after the match either
    reject(&format!(
        "{FN_OK} متغير ن = بعض(\"abc\"); طابق ن {{ بعض(س) => {{}} لا_شئ => {{}} }}; متغير ت = س;{FN_END}"
    ));
}

#[test]
fn shadow_after_match_is_clean() {
    // re-declaring the same name AFTER the match is a fresh binding, no conflict
    ok(&format!(
        "{FN_OK} متغير ن = بعض(42); طابق ن {{ بعض(ص) => {{ اطبع(1) }} لا_شئ => {{}} }}; متغير ص: عدد = 99; اطبع(ص);{FN_END}"
    ));
}

#[test]
fn non_pattern_arms_untouched() {
    // literal / wildcard arms, exhaustiveness — zero scope change
    ok("دالة main() -> عدد { طابق صحيح { صحيح => 1, خطأ => 2 } ارجع 0 }");
    ok("دالة main() -> عدد { طابق 1 { 1 => 1, _ => 2 } ارجع 0 }");
    ok("دالة main() -> عدد { متغير ن = بعض(42); طابق ن { بعض(ص) => { اطبع(ص) } لا_شئ => {} }; ارجع 0 }");
}
