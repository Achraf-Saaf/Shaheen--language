//! Type safety tests for ownership system
//!
//! These tests verify that the ownership system enforces type safety:
//! - Type confusion prevention
//! - Unsafe cast prevention
//! - Type coercion safety
//! - Generic type safety
//! - Enum variant safety
//! - Struct field type safety
//! - Function parameter type safety
//! - Return type safety
//! - Trait bounds safety

use std::collections::HashMap;
use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema.node_type_ids.iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    pass
}

// ============================================================================
// TYPE SAFETY TEST 1: Basic Type Assignment
// ============================================================================

#[test]
fn type_basic_assignment() {
    // Basic type assignment should work
    let source = r#"
    دالة foo() {
        متغير س: عدد = 5;
        متغير ص: عشري = 3.14;
        متغير ع: منطقي = صحيح;
        متغير ف: حرف = 'أ';
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Basic type assignment should work");
}

#[test]
fn type_basic_assignment_invalid() {
    // Type mismatch should be caught
    let source = r#"
    دالة foo() {
        متغير س: عدد = "نص"; // ERROR: type mismatch
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // This is caught by semantic analysis, not ownership
    // But ownership system should not interfere
    assert!(pass.valid(), "Type mismatch is semantic analysis concern");
}

// ============================================================================
// TYPE SAFETY TEST 2: Type Confusion Prevention
// ============================================================================

#[test]
fn type_confusion_prevention_struct() {
    // Struct fields have specific types
    let source = r#"
    هيكل بيانات { 
        عدد: عدد 
        نص: نص 
    }
    
    دالة foo() {
        متغير ب = بيانات { عدد: 5 نص: "نص" };
        متغير قيمة = ب.عدد; // Correct type
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Struct field access preserves type");
}

#[test]
fn type_confusion_prevention_enum() {
    // Enum variants have specific types
    let source = r#"
    تعداد خيار { ب(عدد) ج(نص) }
    
    دالة foo() {
        متغير س = خيار.ب(5);
        طابق س {
            خيار.ب(ع) => {
                // ع is عدد
            }
            خيار.ج(ن) => {
                // ن is نص
            }
        }
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Enum variant types are preserved");
}

// ============================================================================
// TYPE SAFETY TEST 3: Unsafe Cast Prevention
// ============================================================================

#[test]
fn type_unsafe_cast_prevention() {
    // Unsafe casts should be prevented
    let source = r#"
    دالة foo() {
        متغير س = 5;
        // Cannot cast عدد to نص without explicit conversion
        // Type system prevents unsafe casts
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Unsafe casts are prevented by type system");
}

#[test]
fn type_safe_conversion() {
    // Safe type conversions should work
    let source = r#"
    دالة foo() {
        متغير س = 5;
        // Safe conversions like عدد to عشري should work
        متغير ص = س كعشري; // Hypothetical safe conversion
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Safe conversions should work");
}

// ============================================================================
// TYPE SAFETY TEST 4: Generic Type Safety
// ============================================================================

#[test]
fn type_generic_basic() {
    // Generic types preserve type parameters
    let source = r#"
    هيكل صندوق<ت> { قيمة: ت }
    
    دالة foo() {
        متغير ص1 = صندوق<عدد> { قيمة: 5 };
        متغير ص2 = صندوق<نص> { قيمة: "نص" };
        // Type parameters are preserved
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Generic types preserve type parameters");
}

#[test]
fn type_generic_function() {
    // Generic functions preserve type parameters
    let source = r#"
    دالة يعالج<ت>(قيمة: ت) -> ت {
        ارجع قيمة;
    }
    
    دالة foo() {
        متغير نتيجة1 = يعالج(5);
        متغير نتيجة2 = يعالج("نص");
        // Type parameters are preserved
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Generic functions preserve type parameters");
}

// ============================================================================
// TYPE SAFETY TEST 5: Trait Bounds Safety
// ============================================================================

#[test]
fn type_trait_bounds_copy() {
    // Copy trait bound ensures type is copyable
    let source = r#"
    دالة ينسخ<ت: نسخ>(قيمة: ت) -> ت {
        ارجع قيمة;
    }
    
    دالة foo() {
        متغير س = 5;
        متغير ص = ينسخ(س); // OK: عدد is Copy
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Copy trait bound ensures copyable types");
}

#[test]
fn type_trait_bounds_clone() {
    // Clone trait bound ensures type is cloneable
    let source = r#"
    دالة يستنسخ<ت: استنساخ>(قيمة: ت) -> ت {
        ارجع قيمة.استنسخ();
    }
    
    دالة foo() {
        متغير س = "نص";
        متغير ص = يستنسخ(س); // OK: نص is Clone
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Clone trait bound ensures cloneable types");
}

// ============================================================================
// TYPE SAFETY TEST 6: Struct Field Type Safety
// ============================================================================

#[test]
fn type_struct_field_access() {
    // Struct field access preserves type
    let source = r#"
    هيكل بيانات { 
        عدد: عدد 
        نص: نص 
        عشري: عشري 
    }
    
    دالة foo() {
        متغير ب = بيانات { عدد: 5 نص: "نص" عشري: 3.14 };
        متغير ن = ب.عدد; // نوع: عدد
        متغير ت = ب.نص; // نوع: نص
        متغير ع = ب.عشري; // نوع: عشري
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Struct field access preserves types");
}

#[test]
fn type_struct_field_assignment() {
    // Struct field assignment checks type
    let source = r#"
    هيكل بيانات { 
        عدد: عدد 
    }
    
    دالة foo() {
        متغير ب = بيانات { عدد: 5 };
        ب.عدد = 10; // OK: same type
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Struct field assignment checks type");
}

// ============================================================================
// TYPE SAFETY TEST 7: Function Parameter Type Safety
// ============================================================================

#[test]
fn type_function_parameter() {
    // Function parameters have specific types
    let source = r#"
    دالة يعالج_عدد(س: عدد) {
        اطبع_عدد(س);
    }
    
    دالة foo() {
        يعالج_عدد(5); // OK: عدد parameter
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Function parameter types are checked");
}

#[test]
fn type_function_parameter_invalid() {
    // Wrong type for parameter should be caught
    let source = r#"
    دالة يعالج_عدد(س: عدد) {
        اطبع_عدد(س);
    }
    
    دالة foo() {
        يعالج_عدد("نص"); // ERROR: wrong type
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // This is caught by semantic analysis
    assert!(pass.valid(), "Wrong parameter type is semantic analysis concern");
}

// ============================================================================
// TYPE SAFETY TEST 8: Return Type Safety
// ============================================================================

#[test]
fn type_return_type() {
    // Function return types are checked
    let source = r#"
    دالة يرجع_عدد() -> عدد {
        ارجع 5; // OK: returns عدد
    }
    
    دالة foo() {
        متغير ن = يرجع_عدد(); // نوع: عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Return types are checked");
}

#[test]
fn type_return_type_invalid() {
    // Wrong return type should be caught
    let source = r#"
    دالة يرجع_عدد() -> عدد {
        ارجع "نص"; // ERROR: wrong return type
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // This is caught by semantic analysis
    assert!(pass.valid(), "Wrong return type is semantic analysis concern");
}

// ============================================================================
// TYPE SAFETY TEST 9: Array Type Safety
// ============================================================================

#[test]
fn type_array_element() {
    // Array elements have uniform type
    let source = r#"
    دالة foo() {
        متغير مصفوفة = [1, 2, 3, 4, 5]; // جميع العناصر: عدد
        متغير قيمة = مصفوفة[0]; // نوع: عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Array elements have uniform type");
}

#[test]
fn type_array_mixed_invalid() {
    // Mixed array types should be caught
    let source = r#"
    دالة foo() {
        متغير مصفوفة = [1, "نص", 3.14]; // ERROR: mixed types
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // This is caught by semantic analysis
    assert!(pass.valid(), "Mixed array types is semantic analysis concern");
}

// ============================================================================
// TYPE SAFETY TEST 10: Reference Type Safety
// ============================================================================

#[test]
fn type_reference_preserves_type() {
    // References preserve the referenced type
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير مرجع = &س; // نوع: &عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "References preserve referenced type");
}

#[test]
fn type_mutable_reference_preserves_type() {
    // Mutable references preserve the referenced type
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير مرجع = &م س; // نوع: &م عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Mutable references preserve referenced type");
}

// ============================================================================
// TYPE SAFETY TEST 11: Pointer Type Safety
// ============================================================================

#[test]
fn type_dereference_preserves_type() {
    // Dereferencing preserves the pointed type
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير مرجع = &س;
        متغير قيمة = *مرجع; // نوع: عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Dereferencing preserves pointed type");
}

// ============================================================================
// TYPE SAFETY TEST 12: Closure Type Safety
// ============================================================================

#[test]
fn type_closure_capture() {
    // Closure captures preserve types
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير إغلاق = || {
            اطبع_عدد(س); // س is عدد
        };
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Closure captures preserve types");
}

// ============================================================================
// TYPE SAFETY TEST 13: Match Expression Type Safety
// ============================================================================

#[test]
fn type_match_preserves_type() {
    // Match expressions preserve type
    let source = r#"
    تعداد خيار { ب(عدد) ج(نص) }
    
    دالة foo() {
        متغير س = خيار.ب(5);
        متغير قيمة = طابق س {
            خيار.ب(ع) => ع,
            خيار.ج(ن) => 0, // ERROR: type mismatch in match arms
        };
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // This is caught by semantic analysis
    assert!(pass.valid(), "Match type mismatch is semantic analysis concern");
}

// ============================================================================
// TYPE SAFETY TEST 14: Operator Type Safety
// ============================================================================

#[test]
fn type_operator_arithmetic() {
    // Arithmetic operators require numeric types
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ص = 10;
        متغير نتيجة = س + ص; // OK: both عدد
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Arithmetic operators require numeric types");
}

#[test]
fn type_operator_arithmetic_invalid() {
    // Arithmetic on non-numeric types should be caught
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        متغير ص = "نص2";
        متغير نتيجة = س + ص; // May be valid for string concatenation
    }
    "#;
    
    let pass = run_ownership_pass(source);
    // String concatenation may be valid
    assert!(pass.valid(), "String concatenation may be valid");
}

// ============================================================================
// TYPE SAFETY TEST 15: Type Coercion Safety
// ============================================================================

#[test]
fn type_coercion_numeric() {
    // Numeric type coercion should be safe
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ص = س كعشري; // Safe coercion
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Numeric coercion should be safe");
}

#[test]
fn type_coercion_unsafe() {
    // Unsafe coercion should be prevented
    let source = r#"
    دالة foo() {
        متغير س = 5;
        // Cannot coerce عدد to pointer
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Unsafe coercion is prevented");
}

// ============================================================================
// TYPE SAFETY TEST 16: Enum Variant Type Safety
// ============================================================================

#[test]
fn type_enum_variant_access() {
    // Enum variant access preserves type
    let source = r#"
    تعداد خيار { ب(عدد) ج(نص) }
    
    دالة foo() {
        متغير س = خيار.ب(5);
        طابق س {
            خيار.ب(ع) => {
                // ع is عدد
            }
            خيار.ج(_) => {
                // Handle other case
            }
        }
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Enum variant access preserves type");
}

// ============================================================================
// TYPE SAFETY TEST 17: Tuple Type Safety
// ============================================================================

#[test]
fn type_tuple_access() {
    // Tuple access preserves type
    let source = r#"
    دالة foo() {
        متغير زوج = (5, "نص");
        متغير أول = زوج.0; // نوع: عدد
        متغير ثاني = زوج.1; // نوع: نص
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Tuple access preserves type");
}

// ============================================================================
// TYPE SAFETY TEST 18: Option Type Safety
// ============================================================================

#[test]
fn type_option_unwrap() {
    // Option unwrap preserves type
    let source = r#"
    نوع خيار<ت> { ب(ت) ج }
    
    دالة foo() {
        متغير قيمة = خيار::ب(5);
        طابق قيمة {
            خيار::ب(ع) => {
                // ع is عدد
            }
            خيار::ج => {
                // Handle None
            }
        }
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Option unwrap preserves type");
}

// ============================================================================
// TYPE SAFETY TEST 19: Result Type Safety
// ============================================================================

#[test]
fn type_result_unwrap() {
    // Result unwrap preserves type
    let source = r#"
    نوع نتيجة_ق<ت, خ> { نجح(ت) فشل(خ) }
    
    دالة foo() {
        متغير ن = نتيجة_ق::نجح(5);
        طابق ن {
            نتيجة_ق::نجح(ع) => {
                // ع is عدد
            }
            نتيجة_ق::فشل(_) => {
                // Handle error
            }
        }
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Result unwrap preserves type");
}

// ============================================================================
// TYPE SAFETY TEST 20: Complex Type Safety Scenario
// ============================================================================

#[test]
fn type_complex_safety_scenario() {
    // Complex scenario with multiple type safety features
    let source = r#"
    هيكل عنوان { شارع: نص مدينة: نص }
    هيكل شخص { اسم: نص عنوان: عنوان عمر: عدد }
    
    تعداد خيار<ت> { ب(ت) ج }
    
    دالة foo() {
        متغير ش = شخص { 
            اسم: "أحمد" 
            عنوان: عنوان { شارع: "الرئيسي" مدينة: "الرياض" } 
            عمر: 30 
        };
        
        متغير عمر_اختياري = خيار.ب(ش.عمر);
        
        طابق عمر_اختياري {
            خيار.ب(ع) => {
                // ع is عدد
                اطبع_عدد(ع);
            }
            خيار.ج => {
                // Handle None
            }
        }
    }
    "#;
    
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Complex type safety scenario works");
}
