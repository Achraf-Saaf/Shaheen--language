// ═══════════════════════════════════════════════════════════════
// Unary Minus Probe — اختبار unary minus في سياقات مختلفة
//
// الهدف: تحديد بدقة هل المشكلة في lexer/parser/AST
// المنهج: كل اختبار هو snippet مستقل يختبر سياقًا واحدًا
// ═══════════════════════════════════════════════════════════════

fn probe(label: &str, code: &str) {
    match shahin::check(code) {
        Ok(_) => println!("  PASS: {}", label),
        Err(errs) => {
            println!("  FAIL: {} — {} error(s):", label, errs.len());
            for e in errs.iter().take(3) {
                println!("    {}", e);
            }
        }
    }
}

#[test]
fn unary_minus_probe_01_var_assign() {
    probe("x = -5", "متغير س = -5");
}

#[test]
fn unary_minus_probe_02_var_expr() {
    probe("x = 0 - 5", "متغير س = 0 - 5");
}

#[test]
fn unary_minus_probe_03_return() {
    probe("return -5", "دالة الرئيسية() -> عدد { ارجع -5 }");
}

#[test]
fn unary_minus_probe_04_func_arg() {
    probe("func(-5)", "دالة قبول(ق: عدد) -> عدد {\n    ارجع ق\n}\nدالة الرئيسية() -> عدد {\n    قبول(-5)\n    رجع 0\n}");
}

#[test]
fn unary_minus_probe_05_binary() {
    probe("x = -5 + 3", "متغير س = -5 + 3");
}

#[test]
fn unary_minus_probe_06_comparison() {
    probe("if -5 < 0", "إذا -5 < 0 {\n    اطبع(\"ok\")\n}");
}

#[test]
fn unary_minus_probe_07_array() {
    probe("array with -5", "متغير م = [-5، 1، 2]");
}

#[test]
fn unary_minus_probe_08_func_return_neg() {
    probe("func returns -5", "دالة جلب() -> عدد {\n    ارجع -5\n}\nدالة الرئيسية() -> عدد {\n    متغير س = جلب()\n    رجع 0\n}");
}

#[test]
fn unary_minus_probe_09_while() {
    probe(
        "while -5 < 0",
        "متغير س = 0\nبينما -5 < 0 {\n    س = س + 1\n}",
    );
}

#[test]
fn unary_minus_probe_10_struct_field() {
    probe("struct field = -5", "هيكل نقطة {\n    س: عدد\n    ص: عدد\n}\nدالة الرئيسية() -> عدد {\n    متغير ن = نقطة { س: -5، ص: 0 }\n    رجع 0\n}");
}
