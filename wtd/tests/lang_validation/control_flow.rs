use crate::runner::*;

pub fn test_control_flow(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Control Flow", "if condition", "SPEC-003");
    run_pipeline_stages(&mut r, "إذا 5 > 3 { متغير س = 1 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Control Flow", "if-else", "SPEC-003");
    run_pipeline_stages(&mut r, "إذا 5 > 3 { متغير س = 1 } والا { متغير س = 2 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Control Flow", "nested if", "SPEC-003");
    run_pipeline_stages(&mut r, "إذا 5 > 3 { إذا 2 > 1 { متغير س = 1 } }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Control Flow", "if as expression", "SPEC-003");
    run_pipeline_stages(&mut r, "متغير س = إذا 5 > 3 { 1 } والا { 2 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Control Flow", "return from fn", "SPEC-003");
    run_pipeline_stages(&mut r, "داله foo() { ارجع 5 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Control Flow", "return early", "SPEC-003");
    run_pipeline_stages(
        &mut r,
        "داله foo(ن) { إذا ن == 0 { ارجع 0 } والا { ارجع ن } }",
    );
    runner.add(r);
}

pub fn test_closures(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Closures", "basic closure", "SPEC-011");
    run_pipeline_stages(&mut r, "متغير د = || { 5 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Closures", "closure with params", "SPEC-011");
    run_pipeline_stages(&mut r, "متغير د = |س| { س + 1 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Closures", "closure captures var", "SPEC-011");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير د = || { س + 1 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Closures", "closure capture mut", "SPEC-011");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير د = || { س = 10 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Closures", "move closure", "SPEC-011");
    run_pipeline_stages(&mut r, "متغير س = 5\nمتغير د = نقل || { س + 1 }");
    runner.add(r);
}

pub fn test_errors(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Error Handling", "try expression", "SPEC-012");
    run_pipeline_stages(&mut r, "متغير س = حاول { 5 } امسك { 0 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Error Handling", "throw expression", "SPEC-012");
    run_pipeline_stages(&mut r, "متغير س = ارم \"خطأ\"");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Error Handling", "question operator", "SPEC-012");
    run_pipeline_stages(&mut r, "داله foo() { ارجع 5? }");
    runner.add(r);
}
