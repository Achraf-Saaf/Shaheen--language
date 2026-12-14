//! E3-G5 (F03-2) arm result-type consistency: assertion suite proving the
//! director-approved rule — when pattern-match arms ACTUALLY return values,
//! those values must be compatible. Arms without a value-return are excluded
//! from the consistency check (mixed matches are legal); no-return matches
//! ACCEPT; annotated-fn return behavior is untouched.
//!
//! Closure criteria (per G5 ruling):
//!   * عدد + عدد → ACCEPT, نص + نص → ACCEPT, عدد + نص → REJECT
//!   * ارجع + no-return → no G5 rejection
//!   * no-return only → ACCEPT
//!   * annotated-return behavior preserved (-> عدد still REJECTs نص arm)
//!   * result type comes from the ارجع VALUE (incl. narrowed payloads),
//!     not from the untyped block.

use shahin::intern::{InternPool, SpanTable};
use shahin::source_manager::FileId;

const SIGN: &str = "e3_g5_f03_arm_consistency";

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
fn g5_same_type_arms_accept() {
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع 2 } } }");
    ok("دالة ف() { متغير خ = بعض(\"أ\"); طابق خ { بعض(س) => { ارجع \"أ\" }, لا_شئ => { ارجع \"ب\" } } }");
    ok("دالة ف() { متغير خ = صحيح; طابق خ { صحيح => { ارجع 1 }, خطأ => { ارجع 2 } } }");
}

#[test]
fn g5_mismatched_arms_reject() {
    reject(
        "دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } } }",
    );
    reject("دالة ف() { متغير خ = بعض(\"أ\"); طابق خ { بعض(س) => { ارجع \"أ\" }, لا_شئ => { ارجع 3 } } }");
    reject("دالة ف(س: منطق) { طابق س { صحيح => { ارجع 1 }, خطأ => { ارجع \"نص\" } } }");
}

#[test]
fn g5_result_from_narrowed_payload() {
    // س narrows to Number; the OTHER arm returns Str → REJECT proves the
    // consistency uses the ارجع value type of a NARROWED payload, not an
    // untyped block.
    reject(
        "دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع \"نص\" } } }",
    );
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع س }, لا_شئ => { ارجع 0 } } }");
}

#[test]
fn g5_mixed_return_and_noreturn_accept() {
    // Director policy: arms without ارجع are excluded from consistency.
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { اطبع(\"x\") } } }");
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { اطبع(س) }, لا_شئ => { ارجع 1 } } }");
    // Director's 3-arm example: A ارجع 1, B اطبع, C ارجع 2 → ACCEPT.
    ok("نوع ثلاثي { أحمر(عدد)، أخضر(عدد)، أزرق(نص) } دالة ف(ت: ثلاثي) { طابق ت { ثلاثي::أحمر => { ارجع 1 }, ثلاثي::أخضر => { اطبع(\"x\") }, ثلاثي::أزرق => { ارجع 2 } } }");
}

#[test]
fn g5_noreturn_only_accept() {
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { اطبع(س) }, لا_شئ => { اطبع(\"x\") } } }");
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { متغير ص = س }, لا_شئ => { متغير ص = 0 } } }");
}

#[test]
fn g5_nonterminal_return_not_counted() {
    // The G5 rule keys on the arm's TERMINAL statement: a value-return that is
    // not last does not contribute (its trailing statements are unreachable and
    // not part of result extraction).
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1; اطبع(2) }, لا_شئ => { ارجع \"نص\" } } }");
}

#[test]
fn g5_annotated_behavior_preserved() {
    // Annotated mismatch still REJECTs (via the ارجع vs declared-return check).
    reject("دالة ف() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } } }");
    // Annotated same-type and mixed arms stay ACCEPT.
    ok("دالة ف() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع 2 } } }");
    ok("دالة ف() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { اطبع(\"x\") } } }");
    ok("دالة ف() -> عدد { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { اطبع(\"x\") } } } ارجع 0");
}

#[test]
fn g5_user_enum_arity_consistency() {
    ok("نوع ثلاثي { أحمر(عدد)، أخضر(عدد)، أزرق(نص) } دالة ف(ت: ثلاثي) -> عدد { طابق ت { ثلاثي::أحمر => { ارجع 1 }, ثلاثي::أخضر => { ارجع 2 }, ثلاثي::أزرق => { ارجع 3 } } }");
    reject("نوع ثلاثي { أحمر(عدد)، أخضر(عدد)، أزرق(نص) } دالة ف(ت: ثلاثي) { طابق ت { ثلاثي::أحمر => { ارجع 1 }, ثلاثي::أخضر => { ارجع 2 }, ثلاثي::أزرق => { ارجع \"نص\" } } }");
}
