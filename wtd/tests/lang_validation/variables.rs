use crate::runner::*;

pub fn test_variables(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Variables", "متغير س = 5 (integer)");
    run_pipeline_stages(&mut r, "متغير س = 5");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س = \"نص\" (string)");
    run_pipeline_stages(&mut r, "متغير س = \"نص\"");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س: عدد = 5 (typed)");
    run_pipeline_stages(&mut r, "متغير س: عدد = 5");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "س = 10 (reassign)");
    run_pipeline_stages(&mut r, "متغير س = 5\nس = 10");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "س += 5 (compound add)");
    run_pipeline_stages(&mut r, "متغير س = 5\nس += 5");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "س -= 3 (compound sub)");
    run_pipeline_stages(&mut r, "متغير س = 5\nس -= 3");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "س *= 2 (compound mul)");
    run_pipeline_stages(&mut r, "متغير س = 5\nس *= 2");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "س /= 2 (compound div)");
    run_pipeline_stages(&mut r, "متغير س = 5\nس /= 2");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س = صحيح (bool)");
    run_pipeline_stages(&mut r, "متغير س = صحيح");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س = خطأ (bool false)");
    run_pipeline_stages(&mut r, "متغير س = خطأ");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س = 3.14 (float)");
    run_pipeline_stages(&mut r, "متغير س = 3.14");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "متغير س = فارغ (null)");
    run_pipeline_stages(&mut r, "متغير س = فارغ");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "multi var decl");
    run_pipeline_stages(&mut r, "متغير س = 1\nمتغير ص = 2");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "shadowing with متغير");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير س = 10");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "ثابت س = 5 (const)");
    run_pipeline_stages(&mut r, "ثابت س = 5");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "expr initializer");
    run_pipeline_stages(&mut r, "متغير س = 2 + 3 * 4");
    r.spec = "SPEC-001";
    runner.add(r);

    let mut r = FeatureResult::new("Variables", "inside block");
    run_pipeline_stages(&mut r, "{\nمتغير س = 5\n}");
    r.spec = "SPEC-001";
    runner.add(r);
}
