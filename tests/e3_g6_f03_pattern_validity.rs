//! E3-G6 (F03-3) pattern-variant validity: assertion suite proving the
//! director-approved rule — every enum-variant pattern in a `طابق` must
//! reference a REAL variant of the discriminant enum with the CORRECT payload
//! arity. Wildcards (``_``) and default branches do NOT bypass validation.
//! Bindings produced by invalid patterns are rejected as undefined variables
//! (they must not survive as escapable TypeVars). Nested patterns keep the
//! G3 arm-scope behavior.
//!
//! Closure criteria (per G6 ruling):
//!   * variant موجود + arity صحيح → ACCEPT
//!   * variant غير موجود → REJECT
//!   * arity أقل  → REJECT
//!   * arity أكثر → REJECT
//!   * valid binding → narrow/type correctly
//!   * invalid binding → not an escapable TypeVar
//!   * `_` → does not bypass pattern validation

use shahin::check;

const SIGN: &str = "e3_g6_f03_pattern_validity";

fn ok(src: &str) {
    assert!(
        check(src).is_ok(),
        "[{}] expected ACCEPT but got REJECT:\n{}",
        SIGN,
        src
    );
}

fn reject(src: &str) {
    assert!(
        check(src).is_err(),
        "[{}] expected REJECT but got ACCEPT:\n{}",
        SIGN,
        src
    );
}

#[test]
fn g6_valid_variant_accept() {
    ok("نوع لون { أحمر، أخضر، أزرق } دالة ف(ك: لون) -> عدد { طابق ك { لون::أحمر => { ارجع 1 }, لون::أخضر => { ارجع 2 }, _ => { ارجع 0 } } }");
    ok("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق) => { اطبع(ق) }, نتيجة::فشل(ر) => { اطبع(ر) } } }");
    // Exact-arity coexistence and the G5 leniency (bare variant binds nothing):
    ok("نوع مزدوج { أزواج(عدد، نص) } دالة ف(ن: مزدوج) { طابق ن { مزدوج::أزواج(ق، ر) => { اطبع(ر) } } }");
    ok("نوع مزدوج { أزواج(عدد، نص) } دالة ف(ن: مزدوج) { طابق ن { مزدوج::أزواج => { اطبع(1) } } }");
    ok("نوع ثلاثي { أحمر(عدد)، أخضر(عدد)، أزرق(نص) } دالة ف(ت: ثلاثي) -> عدد { طابق ت { ثلاثي::أحمر => { ارجع 1 }, ثلاثي::أخضر => { ارجع 2 }, ثلاثي::أزرق => { ارجع 3 } } }");
    ok("متغير خ = بعض(1); دالة ف() { طابق خ { بعض(س) => { اطبع(س) }, لا_شئ => { اطبع(0) } } }");
    ok("متغير خ = بعض(1); دالة ف() { طابق خ { بعض(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
}

#[test]
fn g6_unknown_variant_reject() {
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { لون::أخضر_داكن(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { بعض(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { لون::أحمر => { اطبع(1) }, لون::لا_شئ => { اطبع(0) } } }");
}

#[test]
fn g6_arity_extra_reject() {
    reject("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق، ص) => { اطبع(ص) }, نتيجة::فشل(ر) => { اطبع(ر) } } }");
    reject(
        "متغير خ = بعض(1); دالة ف() { طابق خ { بعض(س، ص) => { اطبع(ص) }, لا_شئ => { اطبع(0) } } }",
    );
}

#[test]
fn g6_arity_missing_reject() {
    // A payloaded variant bound with FEWER arguments than its fields (the true
    // "أقل" case) is rejected; guarded by a multi-field variant.
    reject("نوع مزدوج { أزواج(عدد، نص) } دالة م(س: عدد) { } دالة ف(ن: مزدوج) { طابق ن { مزدوج::أزواج(ق) => { م(ق) } } }");
    // Optional `بعض` without its payload is rejected.
    reject("متغير خ = بعض(1); دالة ف() { طابق خ { بعض() => { اطبع(1) }, لا_شئ => { اطبع(0) } } }");
}

#[test]
fn g6_valid_binding_narrows() {
    ok("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة م(س: عدد) { } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق) => { م(ق) }, نتيجة::فشل(ر) => { اطبع(ر) } } }");
    reject("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة م(س: عدد) { } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق) => { اطبع(ق) }, نتيجة::فشل(ر) => { م(ر) } } }");
}

#[test]
fn g6_invalid_binding_no_escape() {
    // The binding of an invalid pattern is not an escapable TypeVar: using it
    // inside the arm is an undefined-variable error, on top of the pattern
    // diagnostic.
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { لون::أخضر_داكن(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
}

#[test]
fn g6_wildcard_does_not_bypass_validation() {
    // `_` suppresses exhaustiveness but must NOT make an invalid variant valid.
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { لون::أخضر_داكن(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
    reject("نوع لون { أحمر، أخضر } دالة ف(ك: لون) { طابق ك { بعض(س) => { اطبع(س) }, _ => { اطبع(0) } } }");
}

#[test]
fn g6_nested_pattern_keeps_arm_scope() {
    // Payloaded variant patterns (nested via argument bindings) keep the G3
    // arm-scope contract: the binding narrows INSIDE the arm and is NOT
    // visible after the match.
    ok("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق) => { اطبع(ق) }, نتيجة::فشل(ر) => { اطبع(ر) } } }");
    reject("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) { طابق ن { نتيجة::نجاح(ق) => { اطبع(ق) }, نتيجة::فشل(ر) => { اطبع(ر) } } اطبع(ق) }");
}

#[test]
fn g6_scalar_discriminant_rejects_variant_patterns() {
    reject(
        "دالة ف(س: عدد) { طابق س { 1 => { اطبع(1) }, بعض(ص) => { اطبع(2) }, _ => { اطبع(3) } } }",
    );
    ok("دالة ف(س: عدد) { طابق س { 1 => { اطبع(1) }, 2 => { اطبع(2) }, _ => { اطبع(3) } } }");
}
