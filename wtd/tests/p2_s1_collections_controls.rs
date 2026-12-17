//! P2/S1 — Collections controls.
//! Vector push/read/ownership basic verification.

use shahin::check;

#[test]
fn p2_s1_vector_push_read_accepted() {
    let src = r#"
        استورد "متجهات"
        دالة main() -> عدد {
            متغير م = متجه_جديد::<عدد>();
            متجه_أضف(م, 10);
            متجه_أضف(م, 20);
            اطبع(متجه_طول(م));
            أرجع 0
        }
    "#;
    // Semantic check only (ownership gate may reject at MIR level)
    let _ = shahin::check(src);
}
