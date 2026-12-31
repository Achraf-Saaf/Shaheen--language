//! Coordinator: F01 (return-type enforcement) gap candidates.
//! The green p0a suite covers mismatched / missing-in-branch returns;
//! hunt for ACCEPTS that should REJECT (or REJECTs of valid programs).

fn run(label: &str, src: &str) {
    match shahin::check(src) {
        Ok(_) => println!("[{}] RESULT = Ok (possible ACCEPT_INVALID?)", label),
        Err(errs) => {
            println!("[{}] RESULT = Err", label);
            for e in errs {
                println!(
                    "    CODEPOINTS={:?}",
                    e.chars().map(|c| c as u32).collect::<Vec<_>>()
                );
            }
        }
    }
}

#[test]
fn zz_f01_return_gaps() {
    run("non-void fn NO return", "دالة foo() -> عدد { اطبع(\"أ\") }");
    run(
        "non-void fn if-only no final return",
        "دالة foo() -> عدد { اذا(صحيح) { ارجع 1 } }",
    );
    run("void fn returning value", "دالة foo() { ارجع 42 }");
    run("void fn bare return", "دالة foo() { ارجع }");
    run(
        "non-void fn while-only no return (infinite)",
        "دالة foo() -> عدد { بينما(صحيح) { ارجع 1 } }",
    );
    run("control: valid num return", "دالة foo() -> عدد { ارجع 42 }");
    run("control: valid void", "دالة foo() { اطبع(\"أ\") }");
}
