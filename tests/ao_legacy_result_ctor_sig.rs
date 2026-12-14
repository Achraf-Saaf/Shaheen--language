//! E2 (#68) regression cells — AO-LEGACY-RESULT-CTOR-SIG-01.
//!
//! On the default (legacy) route `نجاح(ق)` / `فشل(خ)` are the builtin `نتيجة`
//! constructors, exactly as on the arena route
//! (`semantic_arena.rs::visit_call_expression`): payload in slot 1 or slot 2,
//! the other slot `غير معروف`, one-argument contract. Before the repair the
//! legacy path fell through to the ownership-signature lookup and reported
//! `توقيع الملكية مفقود للدالة 'نجاح'` (E30010) for every construction, which
//! is what made the G8 Result gates (g8_2, g8_8, g8_9) red.
//!
//! The companion fold AO-LEGACY-OPTION-ANNOT-ALIAS-01 maps the annotation
//! spelling `خيار<T>` to `اختياري[T]` **only when the program declares no
//! generic struct/enum of that name** — `src/stdlib/خيارات.sha` declares
//! `هيكل خيار<T>`, and the fold must not swallow it.

use shahin::check;

#[test]
fn success_construction_is_typed_not_a_missing_signature() {
    let src = r#"
    دالة ف() -> عدد {
        متغير ر = نجاح(5);
        ارجع 1;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "`نجاح(x)` must type as a Result constructor, not E30010: {:?}",
        res.err()
    );
}

#[test]
fn failure_construction_is_typed_not_a_missing_signature() {
    let src = r#"
    دالة ف() -> عدد {
        متغير ر = فشل("عطل");
        ارجع 1;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "`فشل(e)` must type as a Result constructor, not E30010: {:?}",
        res.err()
    );
}

#[test]
fn constructor_slots_unify_with_a_result_annotation() {
    let src = r#"
    دالة ف() -> عدد {
        متغير أ: نتيجه<عدد، نص> = نجاح(5);
        متغير ب: نتيجه<عدد، نص> = فشل("عطل");
        ارجع 1;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "the constructed Result must unify with `نتيجه<عدد، نص>`: {:?}",
        res.err()
    );
}

#[test]
fn constructor_requires_exactly_one_argument() {
    let src = r#"
    دالة ف() -> عدد {
        متغير ر = نجاح(1, 2);
        ارجع 1;
    }
    "#;
    let res = check(src);
    let errs = res.expect_err("a two-argument `نجاح` must be rejected");
    assert!(
        errs.iter()
            .any(|e| e.contains("إنشاء 'نجاح' يتطلب وسيطاً واحداً")),
        "expected the constructor arity diagnostic, got: {:?}",
        errs
    );
}

#[test]
fn option_annotation_alias_unifies_with_some() {
    let src = r#"
    دالة ف() -> عدد {
        متغير خ: خيار<عدد> = بعض(5);
        ارجع 1;
    }
    "#;
    let res = check(src);
    assert!(
        res.is_ok(),
        "`خيار<عدد>` must annotate the Optional type: {:?}",
        res.err()
    );
}

#[test]
fn option_annotation_alias_does_not_shadow_a_declared_generic_struct() {
    // زرع ساكن: البرنامج يعرّف هيكلاً عاماً باسم `خيار`، فتبقى التعليمة هيكلاً
    // ولا تُطوى إلى `اختياري` — القيمة `بعض(5)` يجب أن تُرفض بعدم تطابق.
    let src = r#"
    هيكل خيار<T> {
        قيمه: T
    }
    دالة ف() -> عدد {
        متغير س: خيار<عدد> = بعض(5);
        ارجع 1;
    }
    "#;
    let res = check(src);
    let errs = res.expect_err("a declared generic `خيار<T>` must shadow the Optional fold");
    assert!(
        errs.iter()
            .any(|e| e.contains("تضارب في الأنواع") || e.contains("لا يتطابق")),
        "expected a type-mismatch diagnostic against the user struct, got: {:?}",
        errs
    );
}
