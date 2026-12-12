//! #172 soundness guard for the G5 terminal-return repair
//! (AO-LEGACY-TYPE-IDENTITY-FALSE-REJECTS-01).
//!
//! The G5 repair stops a NON-TERMINAL value-return from contributing to an
//! unannotated function's inferred result type. Applied unconditionally it
//! would also stop checking a non-terminal `ارجع` inside a function that DOES
//! declare its return type — turning a false reject into a type-confusion
//! hole. Every cell below is measured on both routes (legacy default and
//! `--arena`); the comments record the observed verdicts of 2026-11-09.

const SIGN: &str = "a_owner_type_soundness_2026_11_09";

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

/// The hardened axis: an explicitly annotated function must still reject a
/// mismatched NON-TERMINAL return. Measured: legacy
/// «نوع الإرجاع 'نص' لا يتطابق مع نوع الدالة المذكور 'عدد'», arena
/// «عدم تطابق النوع: توقع Number ولكن وجد Str (في الدالة 'ف')».
#[test]
fn annotated_nonterminal_mismatch_is_rejected() {
    reject("دالة ف() -> عدد { ارجع \"نص\"; اطبع(1) }");
    // Same inside a nested block (the suppression is per-block; the return
    // axis is still the declared `-> عدد`).
    reject("دالة ف() -> عدد { { ارجع \"نص\"; اطبع(1) } }");
}

/// Control: the same shape with a matching payload stays ACCEPT.
#[test]
fn annotated_nonterminal_matching_payload_is_accepted() {
    ok("دالة ف() -> عدد { ارجع 5; اطبع(1) }");
    ok("دالة ف() -> عدد { { ارجع 5; اطبع(1) } }");
}

/// The G5 rule itself (unannotated inference axis) — the reason #172 exists.
#[test]
fn inferred_nonterminal_return_does_not_contribute() {
    ok("دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1; اطبع(2) }, لا_شئ => { ارجع \"نص\" } } }");
    // A TERMINAL mismatch on the same inferred axis must still be rejected.
    reject(
        "دالة ف() { متغير خ = بعض(1); طابق خ { بعض(س) => { ارجع 1 }, لا_شئ => { ارجع \"نص\" } } }",
    );
}

/// Pinned residual (measured, NOT a policy): an unannotated body whose only
/// value-return is non-terminal infers `Void`, and both routes accept it. The
/// G5 rule excludes the return from result extraction, so no mismatch is
/// reported. Kept as an explicit pin so a future change has to face it.
#[test]
fn void_body_nonterminal_value_return_is_accepted_pinned() {
    ok("دالة ف() { ارجع \"نص\"; اطبع(1) }");
}
