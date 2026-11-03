//! Coordinator discriminator for the E3-F01 / Option==Option conflict.
//!
//! Question: does e3_c5_option_eq_rejected (same-var `خ == خ` -- REJECTED
//! today) fail because of a per-occurrence TypeId identity bug, while
//! two-distinct-vars of the same Optional type (`أ == ب`) ACCEPT?
//!
//! All probes print RESULT + error text to stdout (use --nocapture).

fn run(label: &str, src: &str) {
    match shahin::check(src) {
        Ok(_) => println!("[{}] RESULT = Ok", label),
        Err(errs) => {
            println!("[{}] RESULT = Err", label);
            for e in errs {
                println!(
                    "    MSG codepoints = {:?}",
                    e.chars().map(|c| c as u32).collect::<Vec<_>>()
                );
            }
        }
    }
}

#[test]
fn zz_c5_vs_optional() {
    run(
        "e3_c5_exact (same-var خ==خ via fn return)",
        "دالة جرب() -> خيار<عدد> { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ == خ; ارجع 0 }",
    );
    run(
        "two-var direct بعض (a1_optional_eq_same replica)",
        "دالة main() -> عدد { متغير أ = بعض(1); متغير ب = بعض(1); متغير س = أ == ب; ارجع 0 }",
    );
    run(
        "same-var direct بعض (خ==خ, no fn, no annotation)",
        "دالة main() -> عدد { متغير خ = بعض(1); متغير س = خ == خ; ارجع 0 }",
    );
    run(
        "same-var fn-return خ==خ (no annotation)",
        "دالة جرب() -> خيار { بعض(1) } دالة main() -> عدد { متغير خ = جرب(); متغير س = خ == خ; ارجع 0 }",
    );
    run(
        "control: two-var struct == (baseline accept)",
        "هيكل نقطة { ص: عدد، ع: عدد } دالة main() -> عدد { متغير أ = نقطة { ص: 1، ع: 2 }; متغير ب = نقطة { ص: 1، ع: 2 }; متغير س = أ == ب; ارجع 0 }",
    );
}
