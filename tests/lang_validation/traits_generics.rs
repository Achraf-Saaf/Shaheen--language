use crate::runner::*;

pub fn test_generics(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Generics", "generic fn param", "SPEC-013");
    run_pipeline_stages(&mut r, "داله foo[T](س: T) -> T { ارجع س }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Generics", "generic struct", "SPEC-013");
    run_pipeline_stages(
        &mut r,
        "هيكل صندوق[T] { قيمة: T }\nمتغير س = صندوق[عدد] { قيمة: 5 }",
    );
    runner.add(r);
}

pub fn test_traits(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Traits", "trait definition", "SPEC-014");
    run_pipeline_stages(&mut r, "سمة قابل_للطباعة { داله اطبع() }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Traits", "impl trait for struct", "SPEC-014");
    run_pipeline_stages(&mut r, "سمة قابل_للطباعة { داله اطبع() }\nهيكل نقطة { س: عدد, ص: عدد }\nتنفيذ قابل_للطباعة لنقطة { داله اطبع() { } }");
    runner.add(r);
}

pub fn test_patterns(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Patterns", "if-let pattern", "SPEC-015");
    run_pipeline_stages(&mut r, "إذا طابق س من 1 { }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Patterns", "match expression", "SPEC-015");
    run_pipeline_stages(&mut r, "نوع لون { أحمر, أخضر, أزرق }\nمتغير ل = لون::أحمر\nطابق ل {\nأحمر => 1,\nأخضر => 2,\nأزرق => 3\n}");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Patterns", "match with default", "SPEC-015");
    run_pipeline_stages(
        &mut r,
        "نوع لون { أحمر, أخضر, أزرق }\nمتغير ل = لون::أحمر\nطابق ل {\nأحمر => 1,\n_ => 0\n}",
    );
    runner.add(r);
}
