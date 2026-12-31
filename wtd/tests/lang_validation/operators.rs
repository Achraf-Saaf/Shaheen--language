use crate::runner::*;

pub fn test_operators(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Operators", "addition");
    run_pipeline_stages(&mut r, "متغير س = 5 + 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "subtraction");
    run_pipeline_stages(&mut r, "متغير س = 10 - 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "multiplication");
    run_pipeline_stages(&mut r, "متغير س = 4 * 2");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "division");
    run_pipeline_stages(&mut r, "متغير س = 10 / 2");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "modulo");
    run_pipeline_stages(&mut r, "متغير س = 10 % 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "negation");
    run_pipeline_stages(&mut r, "متغير س = -5");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "boolean not");
    run_pipeline_stages(&mut r, "متغير س = !صحيح");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "equality");
    run_pipeline_stages(&mut r, "متغير س = 5 == 5");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "inequality");
    run_pipeline_stages(&mut r, "متغير س = 5 != 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "less than");
    run_pipeline_stages(&mut r, "متغير س = 3 < 5");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "greater than");
    run_pipeline_stages(&mut r, "متغير س = 5 > 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "less equal");
    run_pipeline_stages(&mut r, "متغير س = 3 <= 5");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "greater equal");
    run_pipeline_stages(&mut r, "متغير س = 5 >= 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "logical and");
    run_pipeline_stages(&mut r, "متغير س = صحيح و خطأ");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "logical or");
    run_pipeline_stages(&mut r, "متغير س = صحيح أو خطأ");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "bitwise and");
    run_pipeline_stages(&mut r, "متغير س = 5 & 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "bitwise or");
    run_pipeline_stages(&mut r, "متغير س = 5 | 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "bitwise xor");
    run_pipeline_stages(&mut r, "متغير س = 5 ^ 3");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "bitwise not");
    run_pipeline_stages(&mut r, "متغير س = ~5");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "precedence mul before add");
    run_pipeline_stages(&mut r, "متغير س = 2 + 3 * 4");
    r.spec = "SPEC-004";
    runner.add(r);

    let mut r = FeatureResult::new("Operators", "precedence parens");
    run_pipeline_stages(&mut r, "متغير س = (2 + 3) * 4");
    r.spec = "SPEC-004";
    runner.add(r);
}
