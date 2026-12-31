use crate::runner::*;

pub fn test_structs(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Structs", "struct definition", "SPEC-006");
    run_pipeline_stages(&mut r, "هيكل نقطة { س: عدد, ص: عدد }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Structs", "struct literal", "SPEC-006");
    run_pipeline_stages(
        &mut r,
        "هيكل نقطة { س: عدد, ص: عدد }\nمتغير ن = نقطة { س: 1, ص: 2 }",
    );
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Structs", "field access", "SPEC-006");
    run_pipeline_stages(
        &mut r,
        "هيكل نقطة { س: عدد, ص: عدد }\nمتغير ن = نقطة { س: 1, ص: 2 }\nمتغير x = ن.س",
    );
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Structs", "struct with ref field", "SPEC-006");
    run_pipeline_stages(&mut r, "هيكل محلل { ت: &تيار, ع: عدد }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Structs", "impl block", "SPEC-006");
    run_pipeline_stages(&mut r, "هيكل نقطة { س: عدد, ص: عدد }\nتنفيذ نقطة { داله جديد(س, ص) -> نقطة { ارجع نقطة { س, ص } } }");
    runner.add(r);
}

pub fn test_enums(runner: &mut ValidationRunner) {
    let mut r = FeatureResult::new_with_spec("Enums", "enum definition", "SPEC-007");
    run_pipeline_stages(&mut r, "نوع لون { أحمر, أخضر, أزرق }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Enums", "enum with expr discriminants", "SPEC-007");
    run_pipeline_stages(&mut r, "نوع لون { أحمر = 1, أخضر = 2, أزرق = 4 }");
    runner.add(r);

    let mut r = FeatureResult::new_with_spec("Enums", "enum variant access", "SPEC-007");
    run_pipeline_stages(&mut r, "نوع لون { أحمر, أخضر, أزرق }\nمتغير ل = لون::أحمر");
    runner.add(r);
}
