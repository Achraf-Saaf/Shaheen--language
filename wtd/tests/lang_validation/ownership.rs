use crate::runner::*;

pub fn test_ownership(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Ownership", "let x = 5; let y = x (copy)");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير ص = س");
    r.spec = "SPEC-010";
    runner.add(r);

    let mut r = FeatureResult::new("Ownership", "borrow &x");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير ص = &س");
    r.spec = "SPEC-010";
    runner.add(r);

    let mut r = FeatureResult::new("Ownership", "mutable borrow &mut x");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير ص = &م س");
    r.spec = "SPEC-010";
    runner.add(r);

    let mut r = FeatureResult::new("Ownership", "dereference *x");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير ص = &س\nمتغير ع = *ص");
    r.spec = "SPEC-010";
    runner.add(r);

    let mut r = FeatureResult::new("Ownership", "fn takes ref param");
    run_pipeline_stages(&mut r, "داله foo(س: &عدد) -> عدد { ارجع *س }");
    r.spec = "SPEC-010";
    runner.add(r);

    let mut r = FeatureResult::new("Ownership", "pass ref to fn");
    run_pipeline_stages(
        &mut r,
        "داله foo(س: &عدد) -> عدد { ارجع *س }\nمتغير ن = 5\nfoo(&ن)",
    );
    r.spec = "SPEC-010";
    runner.add(r);
}
