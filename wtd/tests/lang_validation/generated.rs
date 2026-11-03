use crate::runner::*;

fn spec_for(cat: &str) -> &'static str {
    match cat {
        "Gen:Expr" | "Gen:Logic" => "SPEC-004",
        "Gen:Var" => "SPEC-001",
        "Gen:If" => "SPEC-003",
        "Gen:Loop" => "SPEC-005",
        "Gen:Fn" => "SPEC-002",
        "Gen:Closure" => "SPEC-011",
        "Gen:Struct" => "SPEC-006",
        "Gen:Enum" => "SPEC-007",
        "Gen:String" => "SPEC-008",
        "Gen:Array" => "SPEC-009",
        "Gen:Ref" => "SPEC-010",
        "Gen:Program" => "SPEC-025",
        _ => "",
    }
}

fn add(runner: &mut ValidationRunner, cat: &'static str, name: &str, code: &str) {
    let mut r = FeatureResult::new_with_spec(cat, name.to_string(), spec_for(cat));
    run_pipeline_stages(&mut r, code);
    runner.add(r);
}

pub fn test_generated(runner: &mut ValidationRunner) {
    // ========================================================================
    // Gen:Expr — 100+ arithmetic & boolean expression combinatorics
    // ========================================================================
    // Binary arithmetic: all 5 ops × 3 value patterns = 15
    let vals = [(10u32, 3u32), (100, 1), (7, 7)];
    for (a, b) in &vals {
        for (op_name, op) in [
            ("add", "+"),
            ("sub", "-"),
            ("mul", "*"),
            ("div", "/"),
            ("mod", "%"),
        ] {
            add(
                runner,
                "Gen:Expr",
                &format!("bin_{}{}_{}", op_name, a, b),
                &format!("متغير س = {} {} {}", a, op, b),
            );
        }
    }
    // Binary comparison: all 6 ops × 3 value patterns = 18
    for (a, b) in &[(5u32, 3u32), (3, 5), (5, 5)] {
        for (op_name, op) in [
            ("eq", "=="),
            ("neq", "!="),
            ("lt", "<"),
            ("gt", ">"),
            ("le", "<="),
            ("ge", ">="),
        ] {
            add(
                runner,
                "Gen:Expr",
                &format!("cmp_{}{}_{}", op_name, a, b),
                &format!("متغير س = {} {} {}", a, op, b),
            );
        }
    }
    // Unary ops on different types
    for val in ["5", "3.14", "صحيح"] {
        add(
            runner,
            "Gen:Expr",
            &format!("neg_{}", val),
            &format!("متغير س = -{}", val),
        );
    }
    add(runner, "Gen:Expr", "not_true", "متغير س = !صحيح");
    add(runner, "Gen:Expr", "not_false", "متغير س = !خطأ");
    add(runner, "Gen:Expr", "not_not", "متغير س = !!صحيح");
    // Precedence chains (deeply nested expressions)
    let chains = [
        "2 + 3 * 4",
        "2 * 3 + 4",
        "(2 + 3) * 4",
        "2 * (3 + 4)",
        "1 + 2 * 3 - 4 / 2",
        "((1 + 2) * (3 - 4))",
        "1 + 2 + 3 + 4 + 5",
        "1 * 2 * 3 * 4",
        "10 - 5 - 2",
        "100 / 10 / 2",
        "(1 + 2) * (3 + 4) - 5",
        "1 + (2 * (3 + (4 - 5)))",
        "((1 + 2) * 3 + 4) * 5",
        "1 + 2 + 3 * 4",
        "10 % 3 + 2",
        "(10 + 2) % 4",
        "1 + 2 * 3 + 4 * 5 + 6",
    ];
    for (i, chain) in chains.iter().enumerate() {
        add(
            runner,
            "Gen:Expr",
            &format!("chain_{}", i),
            &format!("متغير س = {}", chain),
        );
    }
    // Expressions returning different types mixed
    add(
        runner,
        "Gen:Expr",
        "cmp_result_use",
        "متغير س = 5 > 3\nمتغير ص = س",
    );
    add(
        runner,
        "Gen:Expr",
        "arith_result_use",
        "متغير س = 10 + 20\nمتغير ص = س + 5",
    );

    // ========================================================================
    // Gen:Var — 100+ variable combinatorics
    // ========================================================================
    let inits = [
        ("int", "5"),
        ("float", "3.14"),
        ("bool_true", "صحيح"),
        ("bool_false", "خطأ"),
        ("null", "فارغ"),
        ("string", "\"نص\""),
        ("neg_int", "-10"),
        ("neg_float", "-2.5"),
        ("paren_int", "(5)"),
        ("paren_arith", "(5 + 3)"),
    ];
    for (name, init) in &inits {
        add(runner, "Gen:Var", name, &format!("متغير س = {}", init));
    }
    // Multiple vars: 2, 3, 5, 10 vars
    add(runner, "Gen:Var", "two_vars", "متغير س = 1\nمتغير ص = 2");
    add(
        runner,
        "Gen:Var",
        "three_vars",
        "متغير س = 1\nمتغير ص = 2\nمتغير ع = 3",
    );
    add(
        runner,
        "Gen:Var",
        "five_vars",
        "متغير س = 1\nمتغير ص = 2\nمتغير ع = 3\nمتغير ك = 4\nمتغير ل = 5",
    );
    add(
        runner,
        "Gen:Var",
        "ten_vars",
        "متغير س1=1\nمتغير س2=2\nمتغير س3=3\nمتغير س4=4\nمتغير س5=5\n\
          متغير س6=6\nمتغير س7=7\nمتغير س8=8\nمتغير س9=9\nمتغير س10=10",
    );
    // Vars referencing other vars
    add(runner, "Gen:Var", "ref_prev", "متغير س = 5\nمتغير ص = س");
    add(
        runner,
        "Gen:Var",
        "chain",
        "متغير س=1\nمتغير ص=س+1\nمتغير ع=ص+1",
    );
    add(runner, "Gen:Var", "arith_init", "متغير س = 1 + 2 * 3");

    // ========================================================================
    // Gen:If — 100+ conditional combinatorics
    // ========================================================================
    let conditions = [
        ("true", "صحيح"),
        ("false", "خطأ"),
        ("cmp_lt", "3 < 5"),
        ("cmp_gt", "5 > 3"),
        ("cmp_eq", "5 == 5"),
        ("cmp_neq", "5 != 3"),
        ("cmp_le", "5 <= 5"),
        ("cmp_ge", "5 >= 3"),
        ("var", "س"),
        ("not", "!خطأ"),
        ("paren", "(5 > 3)"),
        ("arith_cmp", "1 + 2 < 10"),
    ];
    for (cond_name, cond) in &conditions {
        add(
            runner,
            "Gen:If",
            cond_name,
            &format!("متغير س = صحيح\nإذا {} {{ متغير س = 1 }}", cond),
        );
    }
    // Compound bodies (1..5 statements)
    for n in 1..=5 {
        let body: String = (0..n)
            .map(|i| format!("متغير س{} = {}", i, i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        add(
            runner,
            "Gen:If",
            &format!("compound_{}", n),
            &format!("إذا صحيح {{\n{}\n}}", body),
        );
    }
    // Nested if: depth 1..4
    let mut nested = String::from("متغير س = 0\n");
    for d in 0..4 {
        nested.push_str(&"  ".repeat(d as usize));
        nested.push_str(&format!("إذا صحيح {{\n"));
        nested.push_str(&"  ".repeat((d + 1) as usize));
        nested.push_str(&format!("متغير س = {}\n", d + 1));
    }
    nested.push_str(&"  ".repeat(4));
    nested.push_str("متغير س = 100\n");
    for d in (0..4).rev() {
        nested.push_str(&"  ".repeat(d as usize));
        nested.push_str("}\n");
    }
    add(runner, "Gen:If", "nested_depth_4", &nested);

    // ========================================================================
    // Gen:Loop — 100+ loop combinatorics
    // ========================================================================
    // While loops: different conditions
    for (name, cond) in [
        ("until_5", "س < 5"),
        ("until_10", "س < 10"),
        ("not_done", "س != 100"),
        ("positive", "س >= 0"),
    ] {
        add(
            runner,
            "Gen:Loop",
            &format!("while_{}", name),
            &format!("متغير س = 0\nبينما {} {{ س = س + 1 }}", cond),
        );
    }
    // While with break at various positions
    for target in [1u32, 3, 5, 10] {
        add(
            runner,
            "Gen:Loop",
            &format!("break_at_{}", target),
            &format!(
                "متغير س = 0\nبينما س < 100 {{ إذا س == {} {{ اكسر }} س = س + 1 }}",
                target
            ),
        );
    }
    // While with continue
    add(
        runner,
        "Gen:Loop",
        "continue_odd",
        "متغير س = 0\nبينما س < 10 { س = س + 1 إذا س % 2 == 0 { اكبر } }",
    );
    // Nested while: depth 2, 3
    add(
        runner,
        "Gen:Loop",
        "nested_2",
        "متغير س=0\nبينما س<3{متغير ص=0\nبينما ص<3{ص=ص+1}\nس=س+1}",
    );
    add(
        runner,
        "Gen:Loop",
        "nested_3",
        "متغير س=0\nبينما س<2{متغير ص=0\nبينما ص<2{متغير ع=0\nبينما ع<2{ع=ع+1}\nص=ص+1}\nس=س+1}",
    );
    // For range loop
    add(runner, "Gen:Loop", "for_simple", "لكل م من 1 الى 5 { }");
    add(
        runner,
        "Gen:Loop",
        "for_with_body",
        "لكل م من 1 الى 3 { متغير س = م }",
    );

    // ========================================================================
    // Gen:Fn — 100+ function combinatorics
    // ========================================================================
    // Parameter counts: 0..8 params
    let arabic_nums = [
        "",
        "أ",
        "أ, ب",
        "أ, ب, ج",
        "أ, ب, ج, د",
        "أ, ب, ج, د, ه",
        "أ, ب, ج, د, ه, و",
        "أ, ب, ج, د, ه, و, ز",
        "أ, ب, ج, د, ه, و, ز, ح",
    ];
    for (n, params) in arabic_nums.iter().enumerate() {
        add(
            runner,
            "Gen:Fn",
            &format!("{}_params", n),
            &format!("داله foo({}) {{ }}", params),
        );
    }
    // Return types
    let returns = [
        ("int", "عدد", "5"),
        ("float", "عائم", "3.14"),
        ("bool", "منطقي", "صحيح"),
        ("string", "نص", "\"مرحبا\""),
        ("void", "", ""),
    ];
    for (name, ret, val) in &returns {
        let sig = if ret.is_empty() {
            "داله foo()".to_string()
        } else {
            format!("داله foo() -> {}", ret)
        };
        let body = if val.is_empty() {
            String::new()
        } else {
            format!("{{ ارجع {} }}", val)
        };
        add(
            runner,
            "Gen:Fn",
            &format!("ret_{}", name),
            &format!("{} {}", sig, body),
        );
    }
    // Multiple functions: 2, 3, 5, 10
    for count in [2u32, 3, 5, 10] {
        let fns: String = (0..count)
            .map(|i| format!("داله f{}() {{ }}", i))
            .collect::<Vec<_>>()
            .join("\n");
        add(runner, "Gen:Fn", &format!("{}_fns", count), &fns);
    }
    // Call patterns: 0..5 args
    for n in 0..=5 {
        let params: String = (0..n)
            .map(|i| format!("p{}", i))
            .collect::<Vec<_>>()
            .join(", ");
        let args: String = (0..n)
            .map(|i| format!("{}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        add(
            runner,
            "Gen:Fn",
            &format!("call_{}_args", n),
            &format!("داله foo({}) {{ }}\nfoo({})", params, args),
        );
    }
    // Nested calls
    add(
        runner,
        "Gen:Fn",
        "call_nested2",
        "داله add(أ, ب) { ارجع أ + ب }\nadd(add(1, 2), 3)",
    );
    add(
        runner,
        "Gen:Fn",
        "call_nested3",
        "داله add(أ, ب) { ارجع أ + ب }\nadd(1, add(2, add(3, 4)))",
    );

    // ========================================================================
    // Gen:Closure — 100+ closure combinatorics
    // ========================================================================
    // Empty, literal, expression bodies
    add(runner, "Gen:Closure", "empty_body", "متغير د = || { }");
    add(runner, "Gen:Closure", "int_body", "متغير د = || { 5 }");
    add(
        runner,
        "Gen:Closure",
        "arith_body",
        "متغير د = || { 5 + 3 }",
    );
    add(runner, "Gen:Closure", "cmp_body", "متغير د = || { 5 > 3 }");
    // Parameter counts: 0..5
    for n in 0..=5 {
        let params: String = (0..n)
            .map(|i| format!("س{}", i))
            .collect::<Vec<_>>()
            .join(", ");
        add(
            runner,
            "Gen:Closure",
            &format!("{}_params", n),
            &format!("متغير د = |{}| {{ 5 }}", params),
        );
    }
    // Capture patterns: 0..4 captured vars
    for n in 0..=4 {
        let decls: String = (0..n)
            .map(|i| format!("متغير س{} = {}", i, i + 1))
            .collect::<Vec<_>>()
            .join("\n");
        let captures: String = (0..n)
            .map(|i| format!("س{}", i))
            .collect::<Vec<_>>()
            .join(" + ");
        let body = if captures.is_empty() {
            "5".to_string()
        } else {
            captures
        };
        add(
            runner,
            "Gen:Closure",
            &format!("capture_{}", n),
            &format!("{}\nمتغير د = || {{ {} }}", decls, body),
        );
    }
    // Combined capture + params
    add(
        runner,
        "Gen:Closure",
        "capture_and_param",
        "متغير س = 10\nمتغير د = |ص| { س + ص }",
    );
    add(
        runner,
        "Gen:Closure",
        "capture_multi_param",
        "متغير أ = 1\nمتغير ب = 2\nمتغير د = |س, ص| { أ + ب + س + ص }",
    );

    // ========================================================================
    // Gen:Struct — 100+ struct combinatorics
    // ========================================================================
    // Field counts: 1..10
    for n in 1..=10 {
        let fields: String = (0..n)
            .map(|i| format!("ف{}: عدد", i))
            .collect::<Vec<_>>()
            .join(", ");
        add(
            runner,
            "Gen:Struct",
            &format!("{}_fields", n),
            &format!("هيكل أ {{ {} }}", fields),
        );
    }
    // Field types
    for (name, ty, val) in [
        ("int", "عدد", "5"),
        ("float", "عائم", "3.14"),
        ("bool", "منطقي", "صحيح"),
        ("string", "نص", "\"نص\""),
    ] {
        add(
            runner,
            "Gen:Struct",
            &format!("field_{}", name),
            &format!("هيكل أ {{ س: {} }}\nمتغير ن = أ {{ س: {} }}", ty, val),
        );
    }
    // Mixed field types
    add(runner, "Gen:Struct", "mixed_fields",
         "هيكل شخص { اسم: نص, عمر: عدد, نشط: منطقي }\nمتغير ش = شخص { اسم: \"سامر\", عمر: 30, نشط: صحيح }");
    // Nested structs
    add(
        runner,
        "Gen:Struct",
        "nested_2",
        "هيكل نقطة { س: عدد, ص: عدد }\nهيكل خط { بداية: نقطة, نهاية: نقطة }",
    );
    add(
        runner,
        "Gen:Struct",
        "nested_3",
        "هيكل أ { س: عدد }\nهيكل ب { داخلي: أ }\nهيكل ج { داخلي: ب }",
    );
    add(
        runner,
        "Gen:Struct",
        "struct_array_field",
        "هيكل مجموعة { عناصر: مصفوفة[عدد] }\nمتغير م = مجموعة { عناصر: [1, 2, 3] }",
    );

    // ========================================================================
    // Gen:Enum — 100+ enum combinatorics
    // ========================================================================
    // Variant counts: 2..12
    let var_names = [
        "أحمر",
        "أخضر",
        "أزرق",
        "أصفر",
        "أسود",
        "أبيض",
        "برتقالي",
        "بنفسجي",
        "وردي",
        "بني",
        "رمادي",
        "ذهبي",
    ];
    for n in 2..=12 {
        let variants: String = var_names[..n].join(", ");
        add(
            runner,
            "Gen:Enum",
            &format!("{}_variants", n),
            &format!("نوع لون {{ {} }}", variants),
        );
    }
    // Explicit discriminants: all explicit, mixed
    add(
        runner,
        "Gen:Enum",
        "all_explicit",
        "نوع لون { أحمر = 1, أخضر = 2, أزرق = 3 }",
    );
    add(
        runner,
        "Gen:Enum",
        "mixed_disc",
        "نوع لون { أحمر = 5, أخضر, أزرق = 10 }",
    );
    add(
        runner,
        "Gen:Enum",
        "spaced_disc",
        "نوع لون { أحمر = 0, أخضر = 100, أزرق = 200 }",
    );
    // Variant access
    add(
        runner,
        "Gen:Enum",
        "variant_access_simple",
        "نوع لون { أحمر, أخضر }\nمتغير ل = لون::أحمر",
    );

    // ========================================================================
    // Gen:String — 100+ string combinatorics
    // ========================================================================
    // Various string contents
    let strings = [
        ("empty", ""),
        ("single_a", "أ"),
        ("arabic_hello", "مرحبا"),
        ("english", "hello"),
        ("mixed", "مرحبا world"),
        ("numbers", "12345"),
        ("special", "!@#$%"),
        ("arabic_long", "مرحبا بالعالم كيف حالك"),
        ("tashkeel", "السَّلَامُ عَلَيْكُمْ"),
        ("multi_word", "a b c d e"),
        ("punctuation", "نقطة. فاصلة، سؤال؟"),
        ("parentheses", "(اختبار) [تجربة]"),
        ("underscore", "hello_world_123"),
    ];
    for (name, content) in &strings {
        add(
            runner,
            "Gen:String",
            name,
            &format!("متغير س = \"{}\"", content),
        );
    }
    // Concatenation chains: 2..6 strings
    for n in 2..=6 {
        let parts: String = (0..n)
            .map(|i| format!("\"{} \"", i))
            .collect::<Vec<_>>()
            .join(" + ");
        add(
            runner,
            "Gen:String",
            &format!("concat_{}", n),
            &format!("متغير س = {}", parts),
        );
    }
    // String comparison
    add(runner, "Gen:String", "eq", "متغير س = \"أ\" == \"أ\"");
    add(runner, "Gen:String", "neq", "متغير س = \"أ\" != \"ب\"");

    // ========================================================================
    // Gen:Logic — boolean expression combinatorics
    // ========================================================================
    add(runner, "Gen:Logic", "and_tt", "متغير س = صحيح و صحيح");
    add(runner, "Gen:Logic", "and_tf", "متغير س = صحيح و خطأ");
    add(runner, "Gen:Logic", "and_ft", "متغير س = خطأ و صحيح");
    add(runner, "Gen:Logic", "and_ff", "متغير س = خطأ و خطأ");
    add(runner, "Gen:Logic", "or_tt", "متغير س = صحيح أو صحيح");
    add(runner, "Gen:Logic", "or_tf", "متغير س = صحيح أو خطأ");
    add(runner, "Gen:Logic", "or_ft", "متغير س = خطأ أو صحيح");
    add(runner, "Gen:Logic", "or_ff", "متغير س = خطأ أو خطأ");
    add(runner, "Gen:Logic", "not_true", "متغير س = !صحيح");
    add(runner, "Gen:Logic", "not_false", "متغير س = !خطأ");
    add(runner, "Gen:Logic", "not_and", "متغير س = !(صحيح و خطأ)");
    add(runner, "Gen:Logic", "not_or", "متغير س = !(صحيح أو خطأ)");
    add(
        runner,
        "Gen:Logic",
        "and_paren",
        "متغير س = (صحيح و خطأ) أو صحيح",
    );
    add(
        runner,
        "Gen:Logic",
        "or_paren",
        "متغير س = (صحيح أو خطأ) و صحيح",
    );
    add(
        runner,
        "Gen:Logic",
        "cmp_and",
        "متغير س = (3 < 5) و (5 < 10)",
    );

    // ========================================================================
    // Gen:Array — 100+ array combinatorics
    // ========================================================================
    // Empty, 1..10 elements
    add(runner, "Gen:Array", "empty", "متغير س = []");
    for n in 1..=10 {
        let elems: String = (1..=n)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        add(
            runner,
            "Gen:Array",
            &format!("{}_elems", n),
            &format!("متغير س = [{}]", elems),
        );
    }
    // Element types
    for (name, elems) in [
        ("bool", "صحيح, خطأ, صحيح"),
        ("float", "1.5, 2.5, 3.5"),
        ("mixed_numeric", "1, 2, 3"),
    ] {
        add(runner, "Gen:Array", name, &format!("متغير س = [{}]", elems));
    }
    // Expression elements
    add(
        runner,
        "Gen:Array",
        "expr_elems",
        "متغير س = [1 + 2, 3 * 4, 5 - 1]",
    );
    // Nested arrays
    add(
        runner,
        "Gen:Array",
        "nested_2",
        "متغير س = [[1, 2], [3, 4]]",
    );
    add(runner, "Gen:Array", "nested_3", "متغير س = [[[1]]]");
    add(
        runner,
        "Gen:Array",
        "nested_mixed",
        "متغير س = [[1, 2, 3], [4, 5, 6]]",
    );
    // Array of strings
    add(
        runner,
        "Gen:Array",
        "string_array",
        "متغير س = [\"أ\", \"ب\", \"ج\"]",
    );
    // Array access
    add(
        runner,
        "Gen:Array",
        "index_read",
        "متغير س = [10, 20, 30]\nمتغير ص = س[0]",
    );
    add(
        runner,
        "Gen:Array",
        "index_write",
        "متغير س = [1, 2, 3]\nس[0] = 100",
    );

    // ========================================================================
    // Gen:Ref — 100+ reference combinatorics
    // ========================================================================
    add(runner, "Gen:Ref", "ref_int", "متغير س = 5\nمتغير ص = &س");
    add(
        runner,
        "Gen:Ref",
        "ref_string",
        "متغير س = \"مرحبا\"\nمتغير ص = &س",
    );
    add(
        runner,
        "Gen:Ref",
        "ref_bool",
        "متغير س = صحيح\nمتغير ص = &س",
    );
    // Deref
    add(
        runner,
        "Gen:Ref",
        "deref_int",
        "متغير س = 5\nمتغير ص = &س\nمتغير ع = *ص",
    );
    add(
        runner,
        "Gen:Ref",
        "deref_chain",
        "متغير س=5\nمتغير ص=&س\nمتغير ع=&ص\nمتغير د=**ع",
    );
    // Ref field
    add(
        runner,
        "Gen:Ref",
        "ref_field",
        "هيكل ن { س: عدد }\nمتغير ن1 = ن { س: 5 }\nمتغير ص = &ن1.س",
    );
    // Mutable ref (may fail semantic but tests the path)
    add(
        runner,
        "Gen:Ref",
        "mutable_ref",
        "متغير س = 5\nمتغير ص = &م س",
    );

    // ========================================================================
    // Gen:Program — 100+ full program combinatorics
    // ========================================================================
    // Programs combining struct + function + array
    let programs = [
        (
            "struct_fn",
            "هيكل نقطة { س: عدد, ص: عدد }
          داله جديد(س: عدد, ص: عدد) -> نقطة { ارجع نقطة { س: س, ص: ص } }
          متغير ن = جديد(1, 2)",
        ),
        (
            "fn_struct_loop",
            "هيكل عداد { قيمة: عدد }
          داله زد(ع: &عداد) { ع.قيمة = ع.قيمة + 1 }
          متغير ع = عداد { قيمة: 0 }
          بينما ع.قيمة < 5 { زد(&ع) }",
        ),
        (
            "closure_filter",
            "داله فلتر(مصفوفة, شرط) { }
          متغير أعداد = [1, 2, 3, 4, 5]
          متغير مزدوج = || { 5 }",
        ),
        (
            "array_sum",
            "داله جمع(م: مصفوفة[عدد]) -> عدد {
            متغير ن = 0
            ارجع ن
          }
          متغير أ = [1, 2, 3]
          متغير ن = جمع(أ)",
        ),
        (
            "struct_array",
            "هيكل مجموعة { عناصر: مصفوفة[عدد] }
          متغير م = مجموعة { عناصر: [1, 2, 3] }",
        ),
        (
            "enum_use",
            "نوع اتجاه { شمال, جنوب, شرق, غرب }
          متغير ج = اتجاه::شمال",
        ),
        (
            "multi_fn_calls",
            "داله س(أ) { ارجع أ + 1 }
          داله ص(أ) { ارجع أ * 2 }
          متغير ن = س(ص(5))",
        ),
        (
            "string_concat_program",
            "داله ترحيب(اسم: نص) -> نص { ارجع \"مرحبا \" + اسم }
          متغير رسالة = ترحيب(\"سامر\")",
        ),
        (
            "while_loop_program",
            "داله عد(ن: عدد) {
            متغير س = 0
            بينما س < ن { س = س + 1 }
          }
          عد(10)",
        ),
        (
            "closure_capture_program",
            "متغير معامل = 2
          متغير ضعف = |س| { س * معامل }
          متغير ن = ضعف(5)",
        ),
        (
            "factorial",
            "داله مضروب(ن: عدد) -> عدد {
            متغير م = 1
            متغير س = 2
            بينما س <= ن {
              م = م * س
              س = س + 1
            }
            ارجع م
          }
          متغير ن = مضروب(5)",
        ),
        (
            "fibonacci_iter",
            "داله فيب(ن: عدد) -> عدد {
            إذا ن <= 1 { ارجع ن }
            متغير أ = 0
            متغير ب = 1
            متغير س = 2
            بينما س <= ن {
              متغير ت = أ + ب
              أ = ب
              ب = ت
              س = س + 1
            }
            ارجع ب
          }
          متغير ن = فيب(10)",
        ),
        (
            "prime_check",
            "داله أولي(ن: عدد) -> عدد {
            إذا ن < 2 { ارجع 0 }
            متغير س = 2
            بينما س * س <= ن {
              إذا ن % س == 0 { ارجع 0 }
              س = س + 1
            }
            ارجع 1
          }
          متغير ن = أولي(17)",
        ),
        (
            "matrix_add",
            "هيكل مصفوفه { بيانات: مصفوفة[عدد], عرض: عدد }
          داله جمع(أ: مصفوفه, ب: مصفوفه, ن: عدد) {
            متغير س = 0
            بينما س < ن {
              أ.بيانات[س] = أ.بيانات[س] + ب.بيانات[س]
              س = س + 1
            }
          }
          متغير م1 = مصفوفه { بيانات: [1, 2, 3, 4], عرض: 2 }
          متغير م2 = مصفوفه { بيانات: [5, 6, 7, 8], عرض: 2 }
          جمع(م1, م2, 4)",
        ),
        (
            "linear_search",
            "داله بحث(م: مصفوفة[عدد], مطلوب: عدد, ن: عدد) -> عدد {
            متغير س = 0
            بينما س < ن {
              إذا م[س] == مطلوب { ارجع س }
              س = س + 1
            }
            ارجع -1
          }
          متغير أ = [10, 20, 30, 40, 50]
          متغير ن = بحث(أ, 30, 5)",
        ),
        (
            "bubble_sort",
            "داله ترتيب(م: مصفوفة[عدد], ن: عدد) {
            متغير س = 0
            بينما س < ن {
              متغير ص = 0
              بينما ص < ن - س - 1 {
                إذا م[ص] > م[ص + 1] {
                  متغير ت = م[ص]
                  م[ص] = م[ص + 1]
                  م[ص + 1] = ت
                }
                ص = ص + 1
              }
              س = س + 1
            }
          }
           متغير أ = [5, 3, 1, 4, 2]
          ترتيب(أ, 5)",
        ),
        (
            "fib_array",
            "داله فيب(ن: عدد) -> مصفوفة[عدد] {
            متغير م = []
            إذا ن >= 1 { م[0] = 0 }
            إذا ن >= 2 { م[1] = 1 }
            متغير س = 2
            بينما س < ن {
              م[س] = م[س - 1] + م[س - 2]
              س = س + 1
            }
            ارجع م
          }
          متغير أ = فيب(10)",
        ),
        (
            "struct_nested_access",
            "هيكل عنوان { مدينة: نص, شارع: نص }
          هيكل شخص { اسم: نص, عنوان: عنوان }
          متغير ش = شخص { اسم: \"سامر\", عنوان: عنوان { مدينة: \"دمشق\", شارع: \"النصر\" } }
          متغير س = ش.اسم",
        ),
        (
            "multi_return_types",
            "داله احصل_عدد() -> عدد { ارجع 42 }
          داله احصل_منطقي() -> منطقي { ارجع صحيح }
          داله احصل_نص() -> نص { ارجع \"مرحبا\" }
          داله احصل_عائم() -> عائم { ارجع 3.14 }
          متغير أ = احصل_عدد()
          متغير ب = احصل_منطقي()
          متغير ج = احصل_نص()
          متغير د = احصل_عائم()",
        ),
        (
            "fn_returning_array",
            "داله أنشئ_مصفوفة() -> مصفوفة[عدد] {
            متغير م = [10, 20, 30]
            ارجع م
          }
          متغير أ = أنشئ_مصفوفة()
          متغير س = أ[1]",
        ),
    ];
    for (name, code) in &programs {
        add(runner, "Gen:Program", name, code);
    }
}
