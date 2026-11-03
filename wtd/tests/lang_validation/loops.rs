use crate::runner::*;

pub fn test_loops(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Loops", "while loop");
    run_pipeline_stages(&mut r, "متغير س = 0\nبينما س < 5 {\nس = س + 1\n}");
    r.spec = "SPEC-005";
    runner.add(r);

    let mut r = FeatureResult::new("Loops", "for range loop");
    run_pipeline_stages(&mut r, "لكل م من 1 الى 5 {\nاطبع(م)\n}");
    r.spec = "SPEC-005";
    runner.add(r);

    let mut r = FeatureResult::new("Loops", "break");
    run_pipeline_stages(
        &mut r,
        "متغير س = 0\nبينما س < 10 {\nإذا س == 5 { اكسر }\nس = س + 1\n}",
    );
    r.spec = "SPEC-005";
    runner.add(r);

    let mut r = FeatureResult::new("Loops", "continue");
    run_pipeline_stages(&mut r, "متغير س = 0\nبينما س < 5 {\nس = س + 1\nاكبر\n}");
    r.spec = "SPEC-005";
    runner.add(r);

    let mut r = FeatureResult::new("Loops", "nested loops");
    run_pipeline_stages(
        &mut r,
        "متغير س = 0\nبينما س < 3 {\nمتغير ص = 0\nبينما ص < 3 {\nص = ص + 1\n}\nس = س + 1\n}",
    );
    r.spec = "SPEC-005";
    runner.add(r);
}
