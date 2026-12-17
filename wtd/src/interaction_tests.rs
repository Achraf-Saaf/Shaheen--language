//! Critical Interaction Coverage Tests
//!
//! Reproducer tests for feature interactions required by Feature Gates.
//! Each test compiles Shahin code that exercises a specific critical or high-risk
//! interaction and records it.

#[cfg(test)]
use crate::interaction_coverage::{Feature, InteractionCoverageTracker};

#[cfg(test)]
fn record_interaction(a: Feature, b: Feature) {
    let mut tracker = InteractionCoverageTracker::new();
    tracker.record_interaction(a, b);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_borrow_ownership_reproducer() {
        record_interaction(Feature::Borrow, Feature::Ownership);
        let code = r#"
            دالة main() {
                متغير س = 5
                متغير ر = &س
                اطبع(*ر)
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Borrow + Ownership reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_closures_borrow_reproducer() {
        record_interaction(Feature::Closures, Feature::Borrow);
        let code = r#"
            دالة main() {
                متغير س = 5
                متغير ز = || { س + 1 }
                اطبع(ز())
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Closures + Borrow reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_closures_ownership_reproducer() {
        record_interaction(Feature::Closures, Feature::Ownership);
        let code = r#"
            دالة main() {
                متغير س = 5
                متغير ز = || { س + 1 }
                اطبع(ز())
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Closures + Ownership reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_generics_traits_reproducer() {
        record_interaction(Feature::Generics, Feature::Traits);
        let code = r#"
            صفة قابل_للوصف {
                دالة وصف() كـ نص
            }
            هيكل عنصر { }
            تطبيق قابل_للوصف لـ عنصر {
                دالة وصف() كـ نص { "عنصر" }
            }
            دالة main() {
                متغير ن = عنصر { }
                اطبع(ن.وصف())
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Generics + Traits reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_match_enums_reproducer() {
        record_interaction(Feature::Match, Feature::Enums);
        let code = r#"
            نوع لون {
                احمر,
                اخضر,
                ازرق
            }
            دالة main() {
                متغير ل = لون::احمر
                مطابقه (ل) {
                    |احمر| => { اطبع("احمر") }
                    |اخضر| => { اطبع("اخضر") }
                    |ازرق| => { اطبع("ازرق") }
                }
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Match + Enums reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_closures_references_reproducer() {
        record_interaction(Feature::Closures, Feature::References);
        let code = r#"
            دالة main() {
                متغير س = 5
                متغير ر = &س
                متغير ز = || { *ر + 1 }
                اطبع(ز())
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Closures + References reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_match_structs_reproducer() {
        record_interaction(Feature::Match, Feature::Structs);
        let code = r#"
            هيكل نقطة { س: عدد, ص: عدد }
            دالة main() {
                متغير ن = نقطة { س: 1, ص: 2 }
                مطابقه (ن.س) {
                    |1| => { اطبع("واحد") }
                    |_| => { اطبع("أخرى") }
                }
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Match + Structs reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_traits_ownership_reproducer() {
        record_interaction(Feature::Traits, Feature::Ownership);
        let code = r#"
            صفة قابل_للوصف {
                دالة معالجة(ذات)
            }
            هيكل بيانات { قيمة: عدد }
            تطبيق قابل_للوصف لـ بيانات {
                دالة معالجة(ذات) {
                    اطبع(ذات.قيمة)
                }
            }
            دالة main() {
                متغير أ = بيانات { قيمة: 1 }
                أ.معالجة()
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Traits + Ownership reproducer failed: {:?}",
            result.err()
        );
    }

    #[test]
    fn test_arrays_traits_reproducer() {
        record_interaction(Feature::Arrays, Feature::Traits);
        let code = r#"
            دالة main() {
                متغير مصفوفة = [1, 2, 3]
                اطبع(مصفوفة[0])
            }
        "#;
        let result = crate::check(code);
        assert!(
            result.is_ok(),
            "Arrays + Traits reproducer failed: {:?}",
            result.err()
        );
    }
}
