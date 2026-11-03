use crate::runner::*;

pub fn test_functions(runner: &mut ValidationRunner) {
    // Basic function
    let mut r = FeatureResult::new("Functions", "simple no-param fn");
    run_pipeline_stages(&mut r, "داله foo() { }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn with return value");
    run_pipeline_stages(&mut r, "داله foo() { ارجع 5 }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn with params");
    run_pipeline_stages(&mut r, "داله جمع(أ, ب) { ارجع أ + ب }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn with typed params");
    run_pipeline_stages(&mut r, "داله foo(س: عدد) { ارجع س }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn with return type arrow");
    run_pipeline_stages(&mut r, "داله foo() -> عدد { ارجع 5 }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn with typed ref param");
    run_pipeline_stages(&mut r, "داله foo(س: &عدد) { ارجع س }");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn call expr");
    run_pipeline_stages(&mut r, "داله foo() { }\nfoo()");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "fn call with args");
    run_pipeline_stages(&mut r, "داله جمع(أ, ب) { ارجع أ + ب }\nمتغير س = جمع(3, 4)");
    r.spec = "SPEC-002";
    runner.add(r);

    let mut r = FeatureResult::new("Functions", "recursive fn");
    run_pipeline_stages(
        &mut r,
        "داله fac(ن) { إذا ن <= 1 { ارجع 1 } { ارجع ن * fac(ن - 1) } }",
    );
    r.spec = "SPEC-002";
    runner.add(r);
}
