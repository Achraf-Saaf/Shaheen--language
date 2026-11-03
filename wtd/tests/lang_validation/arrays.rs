use crate::runner::*;

pub fn test_arrays(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Arrays", "array literal");
    run_pipeline_stages(&mut r, "متغير س = [1, 2, 3]");
    r.spec = "SPEC-009";
    runner.add(r);

    let mut r = FeatureResult::new("Arrays", "index access");
    run_pipeline_stages(&mut r, "متغير س = [1, 2, 3]\nمتغير ص = س[0]");
    r.spec = "SPEC-009";
    runner.add(r);

    let mut r = FeatureResult::new("Arrays", "index assign");
    run_pipeline_stages(&mut r, "متغير س = [1, 2, 3]\nس[0] = 10");
    r.spec = "SPEC-009";
    runner.add(r);

    let mut r = FeatureResult::new("Arrays", "nested array");
    run_pipeline_stages(&mut r, "متغير س = [[1, 2], [3, 4]]");
    r.spec = "SPEC-009";
    runner.add(r);

    let mut r = FeatureResult::new("Arrays", "string array");
    run_pipeline_stages(&mut r, "متغير س = [\"أ\", \"ب\", \"ج\"]");
    r.spec = "SPEC-009";
    runner.add(r);
}
