use crate::runner::*;

pub fn test_strings(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new("Strings", "string literal");
    run_pipeline_stages(&mut r, "متغير س = \"مرحبا\"");
    r.spec = "SPEC-008";
    runner.add(r);

    let mut r = FeatureResult::new("Strings", "string concat");
    run_pipeline_stages(&mut r, "متغير س = \"مرحبا\" + \" \" + \"بالعالم\"");
    r.spec = "SPEC-008";
    runner.add(r);

    let mut r = FeatureResult::new("Strings", "emoji in string");
    run_pipeline_stages(&mut r, "متغير س = \"🌍👋\"");
    r.spec = "SPEC-008";
    runner.add(r);

    let mut r = FeatureResult::new("Strings", "Arabic RTL string");
    run_pipeline_stages(&mut r, "متغير س = \"السلام عليكم\"");
    r.spec = "SPEC-008";
    runner.add(r);

    let mut r = FeatureResult::new("Strings", "Arabic with tashkeel");
    run_pipeline_stages(&mut r, "متغير س = \"بِسْمِ اللَّهِ\"");
    r.spec = "SPEC-008";
    runner.add(r);

    let mut r = FeatureResult::new("Strings", "mixed script string");
    run_pipeline_stages(&mut r, "متغير س = \"Hello مرحبا 123\"");
    r.spec = "SPEC-008";
    runner.add(r);
}
