// WP-L3: `تنفيذ` / `تطبيق` method bodies are function bodies.
//
// Before WP-L3 the front end registered impl method signatures only, so a name
// error or a use-after-move inside one compiled silently (the MIR/gate layers
// might still reject later, but the front end reported nothing).

fn errors(source: &str) -> Vec<String> {
    match shahin::check(source) {
        Ok(_) => Vec::new(),
        Err(errors) => errors,
    }
}

#[test]
fn impl_body_undefined_name_is_rejected() {
    let errors = errors(
        r#"
        هيكل صندوق {
            قيمة: عدد
        }

        تنفيذ صندوق {
            دالة اقرأ(ذات) -> عدد {
                أرجع متغير_غير_معرف
            }
        }

        دالة رئيسية() {
            اطبع("مرحبا")
        }
        "#,
    );
    assert!(
        errors.iter().any(|e| e.contains("غير معرّف")),
        "expected an undefined-name diagnostic, got: {errors:?}"
    );
}

#[test]
fn impl_body_receiver_and_parameters_are_in_scope() {
    let result = shahin::check(
        r#"
        هيكل صندوق {
            قيمة: عدد
        }

        تنفيذ صندوق {
            دالة اقرأ(ذات, زيادة: عدد) -> عدد {
                متغير ن = ذات.قيمة
                أرجع ن + زيادة
            }
        }

        دالة رئيسية() {
            اطبع("مرحبا")
        }
        "#,
    );
    assert!(result.is_ok(), "valid impl method rejected: {result:?}");
}

#[test]
fn trait_impl_body_undefined_name_is_rejected() {
    let errors = errors(
        r#"
        صفة قياس {
            دالة قس(ذات)
        }

        هيكل صندوق {
            قيمة: عدد
        }

        تطبيق قياس لـ صندوق {
            دالة قس(ذات) {
                أرجع متغير_غير_معرف
            }
        }

        دالة رئيسية() {
            اطبع("مرحبا")
        }
        "#,
    );
    assert!(
        errors.iter().any(|e| e.contains("غير معرّف")),
        "expected an undefined-name diagnostic, got: {errors:?}"
    );
}

#[test]
fn impl_body_local_use_after_move_is_rejected() {
    let errors = errors(
        r#"
        هيكل عقدة {
            قيمة: عدد
        }

        تنفيذ عقدة {
            دالة تجربة(ذات) {
                متغير أ = عقدة { قيمة: 1 }
                متغير ب = أ
                متغير ج = أ
            }
        }

        دالة رئيسية() {
            اطبع("مرحبا")
        }
        "#,
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("منقول") || e.contains("نقل")),
        "expected a use-after-move diagnostic, got: {errors:?}"
    );
}
