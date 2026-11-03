//! Stress tests for ownership system - complex scenarios for large projects
//!
//! These tests simulate real-world complex ownership patterns that would appear
//! in large, production codebases. They go beyond basic unit tests to verify
//! that the ownership system can handle:
//! - Deep nesting of ownership operations
//! - Complex borrow chains
//! - Large-scale data structures
//! - Performance under stress
//! - Edge cases in complex scenarios

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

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
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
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

// R3-B.4: NLL last-use tests need REAL source spans — the dummy (0,0)
// locations produced by the plain harness cannot express "write after the
// holder's last use" (loc > start never holds, so the borrow is reported
// live forever). Same pattern as ownership_r3b::run_ownership_pass_with_spans.
fn run_ownership_pass_with_spans(source: &str) -> OwnershipPass {
    use shahin::ast_arena::Node;
    use shahin::convert::{convert_program_with_resolver, SourceSpanResolver};
    use shahin::intern::{Arena, SpanTable};
    use shahin::source_manager::{SourceManager, SourceSpan};

    struct ManagerResolver<'a> {
        sm: &'a SourceManager,
    }
    impl SourceSpanResolver for ManagerResolver<'_> {
        fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
            let file = self.sm.get(span.file)?;
            let sl = file.line_col(span.start)?;
            let el = file.line_col(span.end).unwrap_or(sl);
            Some((
                sl.line as usize,
                sl.column as usize,
                el.line as usize,
                el.column as usize,
            ))
        }
    }

    let id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        id,
        std::path::PathBuf::from("r3b_stress_span.sha"),
        source.to_string(),
    );

    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, id);
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root): (Arena<Node>, _) = {
        let resolver = ManagerResolver { sm: &sm };
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &resolver)
    };

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    pass.set_spans(spans);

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
// STRESS TEST 1: Deep Nesting of Ownership Operations
// ============================================================================

#[test]
fn stress_deep_nesting_ownership() {
    // Test deeply nested scopes with complex ownership patterns
    let source = r#"
    هيكل أ { ب: نص }
    هيكل ب { ج: أ }
    هيكل ج { د: ب }
    هيكل د { ه: ج }
    هيكل ه { و: د }
    
    دالة foo() {
        متغير و = ه { و: د { ه: ج { د: ب { ج: أ { ب: "نص" } } } } };
        {
            {
                {
                    {
                        {
                            متغير نص = و.و.ه.د.ج.ب;
                        }
                    }
                }
            }
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Deep nesting with field access should be valid"
    );
}

#[test]
fn stress_deep_nesting_with_mixed_borrows() {
    // Test deeply nested scopes with mixed shared/mutable borrows
    let source = r#"
    دالة foo() {
        متغير س = 5;
        {
            متغير ب1 = &س;
            {
                متغير ب2 = &س;
                {
                    متغير ب3 = &س;
                    {
                        متغير ب4 = &س;
                        {
                            متغير ب5 = &س;
                        }
                    }
                }
            }
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Deep nesting with shared borrows should be valid"
    );
}

// ============================================================================
// STRESS TEST 2: Complex Borrow Chains
// ============================================================================

#[test]
fn stress_long_borrow_chain() {
    // Test a long chain of borrows
    let source = r#"
    هيكل أ { ب: نص }
    هيكل ب { ج: أ }
    هيكل ج { د: ب }
    هيكل د { ه: ج }
    
    دالة foo() {
        متغير د = د { ه: ج { د: ب { ج: أ { ب: "نص" } } } };
        متغير ب1 = &د;
        متغير ب2 = &ب1.ه;
        متغير ب3 = &ب2.د;
        متغير ب4 = &ب3.ج;
        متغير ب5 = &ب4.ب;
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Long borrow chain should be valid");
}

#[test]
fn stress_borrow_chain_with_mutable() {
    // Test borrow chain with mutable borrow at the end
    let source = r#"
    هيكل أ { ب: عدد }
    هيكل ب { ج: أ }
    هيكل ج { د: ب }
    
    دالة foo() {
        متغير ج = ج { د: ب { ج: أ { ب: 5 } } };
        متغير ب1 = &ج;
        متغير ب2 = &ب1.د;
        متغير ب3 = &ب2.ج;
        متغير ب4 = &م ب3.ب;
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Borrow chain ending in mutable should be valid"
    );
}

// ============================================================================
// STRESS TEST 3: Large-Scale Data Structures
// ============================================================================

#[test]
fn stress_large_struct_many_fields() {
    // Test struct with many fields (simulating large data structures)
    let source = r#"
    هيكل بيانات_كبيرة {
        حقل1: نص
        حقل2: نص
        حقل3: نص
        حقل4: نص
        حقل5: نص
        حقل6: نص
        حقل7: نص
        حقل8: نص
        حقل9: نص
        حقل10: نص
    }
    
    دالة foo() {
        متغير ب = بيانات_كبيرة {
            حقل1: "1"
            حقل2: "2"
            حقل3: "3"
            ح_field4: "4"
            حقل5: "5"
            حقل6: "6"
            حقل7: "7"
            حقل8: "8"
            حقل9: "9"
            حقل10: "10"
        };
        متغير م1 = ب.حقل1;
        متغير م2 = ب.حقل2;
        متغير م3 = ب.حقل3;
        متغير م4 = ب.حقل4;
        متغير م5 = ب.حقل5;
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Struct with many fields should handle partial moves correctly"
    );
}

#[test]
fn stress_nested_structs_many_levels() {
    // Test deeply nested structs (simulating complex data models)
    let source = r#"
    هيكل مستوى1 { ب: مستوى2 }
    هيكل مستوى2 { ج: مستوى3 }
    هيكل مستوى3 { د: مستوى4 }
    هيكل مستوى4 { ه: مستوى5 }
    هيكل مستوى5 { و: مستوى6 }
    هيكل مستوى6 { ز: مستوى7 }
    هيكل مستوى7 { ح: مستوى8 }
    هيكل مستوى8 { ط: مستوى9 }
    هيكل مستوى9 { ي: مستوى10 }
    هيكل مستوى10 { ك: نص }
    
    دالة foo() {
        متغير م1 = مستوى1 { ب: مستوى2 { ج: مستوى3 { د: مستوى4 { ه: مستوى5 { و: مستوى6 { ز: مستوى7 { ح: مستوى8 { ط: مستوى9 { ي: مستوى10 { ك: "نص" } } } } } } } } } };
        متغير نص = م1.ب.ج.د.ه.و.ز.ح.ط.ي.ك;
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Deeply nested structs should handle field access correctly"
    );
}

// ============================================================================
// STRESS TEST 4: Complex Control Flow with Ownership
// ============================================================================

#[test]
fn stress_complex_if_else_ownership() {
    // Test complex if-else chains with ownership
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
            إذا صحيح {
                متغير ع = ص;
            } وإلا {
                متغير ف = ص;
            }
        } وإلا {
            متغير ك = س;
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Complex if-else with ownership should be valid"
    );
}

#[test]
fn stress_nested_loops_with_ownership() {
    // Test nested loops with ownership operations
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ي = 0;
        طالما ي < 10 {
            متغير ع = 0;
            طالما ع < 5 {
                متغير ب = &س;
                ع = ع + 1;
            }
            ي = ي + 1;
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Nested loops with borrows should be valid");
}

#[test]
fn stress_match_with_complex_ownership() {
    // Test match expression with complex ownership patterns
    let source = r#"
    نوع خيار { ب(عدد) ج(نص) }
    
    دالة foo() {
        متغير س = خيار::ب(5);
        طابق س {
            خيار::ب(ع) => {
                متغير ص = ع;
            }
            خيار::ج(ن) => {
                متغير ع = ن;
            }
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Match with ownership should be valid");
}

// ============================================================================
// STRESS TEST 5: Function Calls with Complex Ownership
// ============================================================================

#[test]
fn stress_many_function_calls_with_moves() {
    // Test many function calls with move semantics
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة يستهلك1(ب: بيانات) { }
    دالة يستهلك2(ب: بيانات) { }
    دالة يستهلك3(ب: بيانات) { }
    دالة يستهلك4(ب: بيانات) { }
    دالة يستهلك5(ب: بيانات) { }
    
    دالة foo() {
        متغير ب1 = بيانات { قيمة: "1" };
        متغير ب2 = بيانات { قيمة: "2" };
        متغير ب3 = بيانات { قيمة: "3" };
        متغير ب4 = بيانات { قيمة: "4" };
        متغير ب5 = بيانات { قيمة: "5" };
        
        يستهلك1(ب1);
        يستهلك2(ب2);
        يستهلك3(ب3);
        يستهلك4(ب4);
        يستهلك5(ب5);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Many function calls with moves should be valid"
    );
}

#[test]
fn stress_function_return_with_ownership() {
    // Test function returns with complex ownership
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة ينتج() -> بيانات {
        متغير ب = بيانات { قيمة: "نص" };
        ارجع ب;
    }
    
    دالة foo() {
        متغير ب1 = ينتج();
        متغير ب2 = ينتج();
        متغير ب3 = ينتج();
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Function returns with ownership should be valid"
    );
}

// ============================================================================
// STRESS TEST 6: Closures with Complex Ownership
// ============================================================================

#[test]
fn stress_closure_capture_complex() {
    // Test closures capturing multiple variables
    let source = r#"
    دالة foo() {
        متغير س = "نص1";
        متغير ص = "نص2";
        متغير ع = "نص3";
        
        متغير إغلاق1 = || {
            اطبع_نص(س);
        };
        
        متغير إغلاق2 = || {
            اطبع_نص(ص);
        };
        
        متغير إغلاق3 = || {
            اطبع_نص(ع);
        };
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Closures capturing multiple variables should be valid"
    );
}

// ============================================================================
// STRESS TEST 7: Mixed Copy and Move Types
// ============================================================================

#[test]
fn stress_mixed_copy_move_types() {
    // Test complex scenarios with both copy and move types
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة foo() {
        متغير س1 = 5;      // Copy type
        متغير س2 = "نص";   // Move type
        متغير س3 = صحيح;   // Copy type
        متغير س4 = بيانات { قيمة: "نص" }; // Move type
        متغير س5 = 10;     // Copy type
        
        متغير ص1 = س1;     // Copy - valid
        متغير ص2 = س2;     // Move - valid
        متغير ص3 = س3;     // Copy - valid
        متغير ص4 = س4;     // Move - valid
        متغير ص5 = س5;     // Copy - valid
        
        // After moves, copy types still usable
        اطبع_عدد(س1);
        اطبع_منطقي(س3);
        اطبع_عدد(س5);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Mixed copy and move types should be handled correctly"
    );
}

// ============================================================================
// STRESS TEST 8: Reassignment and Reinitialization
// ============================================================================

#[test]
fn stress_complex_reassignment() {
    // Test complex reassignment scenarios
    let source = r#"
    دالة foo() {
        متغير س = "نص1";
        متغير ص = س;      // Move
        س = "نص2";        // Reinitialize
        متغير ع = س;      // Move again
        س = "نص3";        // Reinitialize again
        متغير ف = س;      // Move again
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Complex reassignment should be valid");
}

// ============================================================================
// STRESS TEST 9: Borrow After Last Use (NLL)
// ============================================================================

#[test]
fn stress_nll_complex_scenarios() {
    // Test Non-Lexical Lifetimes in complex scenarios
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &س;
        اطبع_عدد(*ب1);  // Last use of b1
        س = 10;           // Mutation after last valid use - should be OK
        
        متغير ب2 = &س;
        اطبع_عدد(*ب2);  // Last use of b2
        متغير ص = س;     // Copy after last valid use - should be OK
    }
    "#;

    let pass = run_ownership_pass_with_spans(source);
    assert!(
        pass.valid(),
        "NLL should handle complex scenarios correctly"
    );
}

// ============================================================================
// STRESS TEST 10: Partial Moves with Complex Structs
// ============================================================================

#[test]
fn stress_partial_moves_complex() {
    // Test partial moves with complex struct hierarchies
    let source = r#"
    هيكل عنوان { شارع: نص مدينة: نص }
    هيكل شخص { اسم: نص عنوان: عنوان عمر: عدد }
    
    دالة foo() {
        متغير ش = شخص { 
            اسم: "أحمد" 
            عنوان: عنوان { شارع: "الرئيسي" مدينة: "الرياض" } 
            عمر: 30 
        };
        
        متغير الاسم = ش.اسم;      // Partial move
        متغير العنوان = ش.عنوان; // Partial move
        // عمر is still accessible (copy type)
        اطبع_عدد(ش.عمر);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Partial moves with complex structs should be valid"
    );
}

// ============================================================================
// STRESS TEST 11: Invalid Scenarios (Should Fail)
// ============================================================================

#[test]
fn stress_use_after_move_complex() {
    // Test that use-after-move is caught in complex scenarios
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة foo() {
        متغير ب = بيانات { قيمة: "نص" };
        {
            {
                {
                    متغير ص = ب;
                }
            }
        }
        // Using b after move - should fail
        اطبع_نص(ب.قيمة);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "Use-after-move in complex nesting should be caught"
    );
}

#[test]
fn stress_borrow_conflict_complex() {
    // Test that borrow conflicts are caught in complex scenarios
    let source = r#"
    دالة foo() {
        متغير س = 5;
        {
            {
                {
                    متغير ب1 = &س;
                    {
                        {
                            {
                                متغير ب2 = &م س; // Should conflict
                            }
                        }
                    }
                }
            }
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "Borrow conflict in complex nesting should be caught"
    );
}
