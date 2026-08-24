#!/usr/bin/env python3
"""Expand the Shahin fuzzer's random program generator to cover more features."""
import io

path = "src/fuzzer.rs"
with io.open(path, "r", encoding="utf-8", newline="") as f:
    content = f.read()

# --- 1. Expand gen_stmt to cover more statement types ---
old_stmt_start = "fn gen_stmt(rng: &mut SimpleRng, depth: usize) -> String {"
old_stmt_end = "fn gen_expr(rng: &mut SimpleRng, depth: usize) -> String {"
si = content.index(old_stmt_start)
ei = content.index(old_stmt_end)

new_stmt = '''fn gen_stmt(rng: &mut SimpleRng, depth: usize) -> String {
    if depth > 4 {
        return format!("أعد {};\\n", gen_expr(rng, depth));
    }
    match rng.gen_range(0, 9) {
        0 => {
            // Variable declaration
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]);
            let expr = gen_expr(rng, depth + 1);
            format!("متغير {} = {};\\n", var, expr)
        }
        1 => {
            // Assignment
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]);
            let expr = gen_expr(rng, depth + 1);
            format!("{} = {};\\n", var, expr)
        }
        2 => {
            // If statement
            let cond = gen_expr(rng, depth + 1);
            let body1 = gen_stmt(rng, depth + 1);
            if rng.gen_range(0, 2) == 0 {
                format!("إذا ({}) {{\\n{}}}\\n", cond, body1)
            } else {
                let body2 = gen_stmt(rng, depth + 1);
                format!("إذا ({}) {{\\n{}}} وإلا {{\\n{}}}\\n", cond, body1, body2)
            }
        }
        3 => {
            // For loop
            let var = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك"]);
            let start = rng.gen_range(0, 10);
            let end = rng.gen_range(11, 20);
            let body = gen_stmt(rng, depth + 1);
            format!("لكل {} من {} إلى {} {{\\n{}}}\\n", var, start, end, body)
        }
        4 => {
            // While loop
            let cond = gen_expr(rng, depth + 1);
            let body = gen_stmt(rng, depth + 1);
            format!("بينما ({}) {{\\n{}}}\\n", cond, body)
        }
        5 => {
            // Print statement
            let expr = gen_expr(rng, depth + 1);
            format!("اطبع({});\\n", expr)
        }
        6 => {
            // Nested block
            let body = gen_stmt(rng, depth + 1);
            format!("{{\\n{}}}\\n", body)
        }
        7 => {
            // Match statement on enum value
            let var = rng.choose(&["ل", "د", "ح", "و"]);
            let arm1 = gen_stmt(rng, depth + 1);
            let arm2 = gen_stmt(rng, depth + 1);
            format!("طابق ({}) {{ أحمر => {{ {} }} أخضر => {{ {} }} _ => {{}} }}\\n", var, arm1, arm2)
        }
        8 => {
            // Closure variable
            let var = rng.choose(&["د", "ق", "و", "ب"]);
            let body = gen_expr(rng, depth + 1);
            format!("متغير {} = |س| {{ {} }};\\n", var, body)
        }
        _ => {
            // Return statement
            format!("أعد {};\\n", gen_expr(rng, depth + 1))
        }
    }
}

'''
content = content[:si] + new_stmt + content[ei:]

# --- 2. Expand gen_expr to cover more expression types ---
old_expr_start = "fn gen_expr(rng: &mut SimpleRng, depth: usize) -> String {"
old_expr_end = "pub fn generate_random_program(rng: &mut SimpleRng) -> String {"
si = content.index(old_expr_start)
ei = content.index(old_expr_end)

new_expr = '''fn gen_expr(rng: &mut SimpleRng, depth: usize) -> String {
    if depth > 4 {
        // Leaf expression
        match rng.gen_range(0, 6) {
            0 => rng.gen_range(0, 100).to_string(),
            1 => rng.choose(&["صحيح", "خطأ"]).to_string(),
            2 => rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ل"]).to_string(),
            3 => format!("\\"{}\\"", rng.choose(&["نص_تجريبي", "شاهين", "مرحبا", "اختبار"])),
            4 => format!("[{}]", (0..rng.gen_range(1, 4))
                .map(|_| gen_expr(rng, depth + 1))
                .collect::<Vec<_>>()
                .join(", ")),
            _ => rng.gen_range(0, 100).to_string(),
        }
    } else {
        match rng.gen_range(0, 12) {
            0 => {
                // Binary operator
                let op = rng.choose(&["+", "-", "*", "/", ">", "<", "==", "!=", "&&", "||"]);
                format!("({} {} {})", gen_expr(rng, depth + 1), op, gen_expr(rng, depth + 1))
            }
            1 => {
                // Prefix operator
                let op = rng.choose(&["-", "!", "ليس"]);
                format!("({}{})", op, gen_expr(rng, depth + 1))
            }
            2 => {
                // Function call
                let func = rng.choose(&["مجموع", "حساب", "الناتج", "طول", "عد"]);
                let arg1 = gen_expr(rng, depth + 1);
                let arg2 = gen_expr(rng, depth + 1);
                format!("{}({}, {})", func, arg1, arg2)
            }
            3 => {
                // Struct literal
                let strct = rng.choose(&["نقطة", "مستطيل", "شخص"]);
                let f1 = gen_expr(rng, depth + 1);
                let f2 = gen_expr(rng, depth + 1);
                format!("{} {{ س: {}, ص: {} }}", strct, f1, f2)
            }
            4 => {
                // Field access
                let obj = rng.choose(&["س", "ص", "ع", "م", "ن", "ف", "ك", "ع1", "ع2"]);
                let field = rng.choose(&["س", "ص", "ع", "م"]);
                format!("{}.{}", obj, field)
            }
            5 => {
                // Method call
                let obj = rng.choose(&["س", "ص", "ع", "م", "كائن"]);
                let method = rng.choose(&["طول", "عد", "احسب", "اعرض"]);
                format!("{}.{}()", obj, method)
            }
            6 => {
                // Index expression
                let arr = rng.choose(&["س", "ص", "مصفوفة"]);
                let idx = gen_expr(rng, depth + 1);
                format!("{}[{}]", arr, idx)
            }
            7 => {
                // If expression
                let cond = gen_expr(rng, depth + 1);
                let then_expr = gen_expr(rng, depth + 1);
                let else_expr = gen_expr(rng, depth + 1);
                format!("إذا ({}) {{ {} }} وإلا {{ {} }}", cond, then_expr, else_expr)
            }
            8 => {
                // Array literal
                let elems: Vec<_> = (0..rng.gen_range(1, 5))
                    .map(|_| gen_expr(rng, depth + 1))
                    .collect();
                format!("[{}]", elems.join(", "))
            }
            9 => {
                // Enum variant
                let var = rng.choose(&["لون", "اتجاه", "حالة"]);
                let variant = rng.choose(&["أحمر", "أخضر", "يمين", "يسار", "ناجح", "فشل"]);
                format!("{}::{}", var, variant)
            }
            10 => {
                // String concat
                let s1 = gen_expr(rng, depth + 1);
                let s2 = gen_expr(rng, depth + 1);
                format!("({} + {})", s1, s2)
            }
            11 => {
                // Closure invocation
                let var = rng.choose(&["د", "ق", "و", "ب"]);
                let arg = gen_expr(rng, depth + 1);
                format!("{}({})", var, arg)
            }
            _ => rng.gen_range(0, 100).to_string(),
        }
    }
}

'''
content = content[:si] + new_expr + content[ei:]

# --- 3. Expand generate_random_program with enums, nested structs, recursion ---
old_gen_start = "pub fn generate_random_program(rng: &mut SimpleRng) -> String {"
old_gen_end = "/// Run full compilation pipeline on a source code string and capture any crashes"
si = content.index(old_gen_start)
ei = content.index(old_gen_end)

new_gen = '''pub fn generate_random_program(rng: &mut SimpleRng) -> String {
    let mut code = String::new();

    // 1. Declare structures (randomly choose)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل نقطة { س: عدد, ص: عدد }\\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل مستطيل { س: عدد, ص: عدد, ع: عدد }\\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("هيكل شخص { اسم: نص, عمر: عدد }\\n");
    }
    // Nested struct
    if rng.gen_range(0, 4) == 0 {
        code.push_str("هيكل عقد { قيمة: عدد, التالي: صندوق }\\n");
        code.push_str("هيكل صندوق { محتوى: عدد }\\n");
    }
    code.push_str("\\n");

    // 2. Declare enums (randomly choose)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("نوع لون { أحمر, أخضر, أزرق }\\n");
    }
    if rng.gen_range(0, 3) == 0 {
        code.push_str("نوع اتجاه { يمين, يسار }\\n");
    }
    code.push_str("\\n");

    // 3. Declare helper functions
    let func_names = vec!["مجموع", "حساب", "الناتج", "طول", "عد"];
    for name in func_names {
        if rng.gen_range(0, 2) == 0 {
            continue;
        }
        let return_type = rng.choose(&["عدد", "منطقي", "نص"]);
        let body = gen_stmt(rng, 1);
        code.push_str(&format!(
            "دالة {}(س: عدد, ص: عدد) -> {} {{\\n{}}}\\n\\n",
            name, return_type, body
        ));
    }

    // Recursive function (compute factorial)
    if rng.gen_range(0, 3) == 0 {
        code.push_str("دالة مضروب(ن: عدد) -> عدد {\\n");
        code.push_str("  إذا (ن <= 1) { أعد 1; } وإلا { أعد ن * مضروب(ن - 1); }\\n");
        code.push_str("}\\n\\n");
    }

    // 4. Declare main function
    let mut main_body = String::new();
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير س = 0;\\n");
    }
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير ص = 0;\\n");
    }
    if rng.gen_range(0, 2) == 0 {
        main_body.push_str("متغير ل = لون::أحمر;\\n");
    }
    main_body.push_str(&format!("{}", gen_stmt(rng, 1)));
    main_body.push_str(&format!("اطبع(مضروب(3));\\n"));
    code.push_str(&format!("دالة ابدأ() {{\\n{}}}\\n\\nابدأ()", main_body));

    // 5. Optionally, mutate some characters randomly to test syntax errors / resilience
    if rng.gen_range(0, 15) == 0 {
        let mut chars: Vec<char> = code.chars().collect();
        if !chars.is_empty() {
            let pos = rng.gen_range(0, chars.len());
            let corrupt_char = rng.choose(&['{', '}', ';', '!', '@', '#', '$', '%', '^', '*', '\\\\', '/', '?']);
            chars[pos] = *corrupt_char;
        }
        code = chars.into_iter().collect();
    }

    code
}

'''
content = content[:si] + new_gen + content[ei:]

with io.open(path, "w", encoding="utf-8", newline="\n") as f:
    f.write(content)

print("SUCCESS: fuzzer.rs expanded")
