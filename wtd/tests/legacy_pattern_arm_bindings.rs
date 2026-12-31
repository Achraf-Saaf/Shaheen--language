//! AO-LEGACY-PATTERN-BINDING-LOST-01 — the arm bindings of `طابق` and `اذا دع`
//! on the shipping (default CLI) front-end.
//!
//! `normalize_program` rewrites every `طابق` into a `ConditionalExpression` whose
//! arms are `ConditionalBranchKind::Pattern(..)`
//! (`src/normalizer.rs::match_to_conditional`), and the semantic walk receives
//! the NORMALIZED program while MIR lowering receives the ORIGINAL one
//! (`src/main.rs`: `analyzer.analyze_with_arena(&normalized_program, ..)`). The
//! only visitor that declared pattern bindings — `analyze_match_expression`,
//! which calls `analyze_pattern` — therefore never ran on the default CLI, and
//! the normalized arm was a silent `=> {}`.
//!
//! Measured before the repair (identical on `03d7ce2a` and on the older
//! `shahin_snap.exe`, so it was pre-existing and not a fresh regression):
//!   * `طابق ش { شكل::دائره(ن) => ن }` → `[errorE20001] المتغير 'ن' غير معرّف`
//!   * `طابق خ { بعض(ص) => ص }`        → E20001 on `ص`
//!   * `اذا دع س = خ { ص: عدد = س }`   → E20001 on `س`
//!   * 6 valid `نجاح(ق)` arms against a user `نوع نتيجة` → false reject
//!     "نمط التعداد 'نتيجه' لا يتطابق مع النوع المطبوق 'نتيجة'" (the parser
//!     injects `نتيجه` for the builtin spelling, the type table keeps the hamza
//!     form) which is why SRP-01 kept Option/Result payloads in separate probes.
//!
//! These cells pin the repair: bindings exist, they are typed from the
//! discriminant, they die with the arm scope, and an arm on a non-option shape
//! is still rejected instead of being quietly bound to the whole value.

use shahin::check;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SIGN: &str = "ao_legacy_pattern_binding";

fn ok(src: &str) {
    assert!(
        check(src).is_ok(),
        "[{}] expected ACCEPT but got REJECT:\n{}",
        SIGN,
        src
    );
}

fn reject_with(src: &str, needle: &str) {
    match check(src) {
        Err(errs) => assert!(
            errs.iter().any(|e| e.contains(needle)),
            "[{}] expected a diagnostic containing {:?}, got {:?}\n{}",
            SIGN,
            needle,
            errs,
            src
        ),
        Ok(_) => panic!(
            "[{}] expected REJECT containing {:?} but got ACCEPT:\n{}",
            SIGN, needle, src
        ),
    }
}

/// PB1 — an enum-tuple arm's payload name is a real, typed binding.
#[test]
fn pb1_enum_tuple_payload_binds() {
    ok("نوع شكل { دائره(عدد) } دالة ف(ش: شكل) -> عدد { طابق ش { شكل::دائره(ن) => { ارجع ن } } } اطبع_عدد(ف(شكل::دائره(7)));");
    // Multiple payload names, in order, each with its own field type.
    ok("نوع مزدوج { أزواج(عدد، نص) } دالة ف(ن: مزدوج) -> نص { طابق ن { مزدوج::أزواج(ق، ر) => { ارجع ر } } }");
}

/// PB2 — the builtin name families must not become a false reject. The parser
/// writes `نجاح(ق)` with `enum_name:"نتيجه"`; a user `نوع نتيجة` carries the
/// hamza spelling, and a generic instantiation carries its arguments in the name.
#[test]
fn pb2_builtin_name_family_arms_are_accepted() {
    ok("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) -> عدد { طابق ن { نجاح(ق) => { ارجع ق }, فشل(_) => { ارجع 0 } } }");
    ok("نوع نتيجة { نجاح(عدد)، فشل(نص) } دالة ف(ن: نتيجة) -> عدد { طابق ن { نتيجة::نجاح(ق) => { ارجع ق }, نتيجة::فشل(ر) => { اطبع(ر) ارجع 0 } } }");
}

/// PB3 — `خيار` payload arms: the value is `Optional`, not `Enum`, in this layer.
#[test]
fn pb3_option_payload_arm_binds() {
    ok("متغير خ = بعض(42) دالة ف() -> عدد { طابق خ { بعض(ص) => { ارجع ص }, لا_شئ => { ارجع 0 } } }");
    // The none-arm spelling must not be rejected as "requires an enum".
    ok("دالة ف(ن: خيار<عدد>) -> عدد { طابق ن { بعض(ص) => { ارجع ص }, لا_شئ => { ارجع 0 } } }");
}

/// PB4 — `اذا دع` binds the narrowed payload, in the arm scope only.
#[test]
fn pb4_iflet_narrowing_binds() {
    ok("دالة ف() -> عدد { متغير خ = بعض(10) اذا دع س = خ { متغير ص: عدد = س ارجع ص } والا { ارجع 0 } }");
}

/// PB5 — a binding produced by an arm is scoped to that arm. Before the repair
/// this rejected for the wrong reason (the name never existed); now it must
/// reject because the arm scope closed.
#[test]
fn pb5_arm_binding_does_not_escape() {
    // Now the binding exists, so the escape test means something: referencing it
    // after the match must reject because the arm scope closed. Before the repair
    // the same source rejected for the wrong reason (the name never existed).
    reject_with(
        "نوع شكل { دائره(عدد) } دالة ف(ش: شكل) -> عدد { طابق ش { شكل::دائره(ن) => { ارجع 1 } } ارجع ن }",
        "غير معرّف",
    );
    reject_with(
        "دالة ف() -> عدد { متغير خ = بعض(1) اذا دع س = خ { اطبع(س) } ارجع س }",
        "غير معرّف",
    );
}

/// PB6 — payload arity is still enforced; the repair must not accept a pattern
/// that asks for two payloads from a one-field variant.
#[test]
fn pb6_payload_arity_still_rejected() {
    // `check` reports the arena's wording first; both pipelines reject, and the
    // cell pins the rejection plus the reason (arity), not a specific phrasing.
    reject_with(
        "نوع مزدوج { أزواج(عدد) } دالة ف(ن: مزدوج) { طابق ن { مزدوج::أزواج(ق، ر) => { اطبع(ق) } } }",
        "يتوقع",
    );
    reject_with(
        "متغير خ = بعض(1) دالة ف() { طابق خ { بعض(ق، ر) => { اطبع(ق) } } }",
        "يمرِّر",
    );
}

/// PB7 — a non-option/result initialiser in `اذا دع` is rejected rather than
/// silently bound to the whole value (the charter forbids silent acceptance).
#[test]
fn pb7_iflet_on_scalar_is_rejected() {
    reject_with(
        "دالة ف() -> عدد { متغير ن = 5 اذا دع س = ن { اطبع(س) } ارجع 0 }",
        "يتطلب",
    );
}

/// PB8 — the repaired arm reaches MIR and the ownership gate accepts it. This
/// is the gate-surface half of the contract: a pattern arm that moves its
/// payload must not reach code generation untyped, and must not be judged on a
/// binding the front-end never declared.
#[test]
fn pb8_gate_accept_for_payload_move() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let work = root.join("target").join("legacy_pattern_tmp");
    fs::create_dir_all(&work).expect("create legacy-pattern directory");
    let src = work.join("pb8.sha");
    fs::write(
        &src,
        "نوع سجل { عملية(نص) }\n\
         دالة وصف(س: سجل) -> نص {\n\
         \x20   طابق س {\n\
         \x20   \x20   سجل::عملية(ن) => { رجع ن }\n\
         \x20   }\n\
         }\n\
         دالة main() -> عدد {\n\
         \x20   متغير ر = وصف(سجل::عملية(\"شراء\"))\n\
         \x20   اطبع_عدد(1)\n\
         \x20   رجع 0\n\
         }\n",
    )
    .expect("write PB8 fixture");

    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&src)
        .args([
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ])
        .current_dir(&work)
        .output()
        .expect("run Shahin PB8 cell");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    // The gate report is written to stderr; search both streams so the cell does
    // not depend on which one a future change keeps it on.
    let report = format!("{stdout}\n{stderr}");
    assert!(
        out.status.success(),
        "PB8 must reach MIR: status={:?}\nstdout={stdout}\nstderr={stderr}",
        out.status
    );
    assert!(
        report.contains("verdict=Accept"),
        "PB8 gate verdict must be Accept:\n{report}"
    );
    assert!(
        !report.contains("errorE20001"),
        "PB8 must not report an undefined payload binding:\n{report}"
    );
}
