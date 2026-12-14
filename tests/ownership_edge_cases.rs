//! Edge case tests for ownership system
//!
//! These tests focus on edge cases and boundary conditions that could
//! lead to memory safety issues if not handled correctly:
//! - Use-after-move in various contexts
//! - Double-free scenarios
//! - Dangling references
//! - Borrow checker edge cases
//! - Lifetime edge cases
//! - Drop order edge cases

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
        std::path::PathBuf::from("r3b_edge_span.sha"),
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
// EDGE CASE 1: Use-After-Move Variations
// ============================================================================

#[test]
fn edge_use_after_move_basic() {
    // Basic use-after-move should be caught
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        متغير ص = س;
        اطبع_نص(س); // ERROR: use after move
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Use-after-move should be caught");
}

#[test]
fn edge_use_after_move_in_function_call() {
    // Use-after-move when passed to function
    let source = r#"
    هيكل بيانات { قيمة: نص }
    دالة يستهلك(ب: بيانات) { }
    
    دالة foo() {
        متغير ب = بيانات { قيمة: "نص" };
        يستهلك(ب);
        اطبع_نص(ب.قيمة); // ERROR: use after move
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "Use-after-move in function call should be caught"
    );
}

#[test]
fn edge_use_after_move_in_loop() {
    // Use-after-move in loop context
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        متغير ص = س;
        طالما صحيح {
            اطبع_نص(س); // ERROR: use after move
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Use-after-move in loop should be caught");
}

#[test]
fn edge_match_scrutinee_read_valid() {
    // R7.1 = NOT A BUG (2026-08-15): the frozen contract §4.2 does not list
    // `match` as a move context; the semantic analyzer and the MIR backend both
    // read the scrutinee (Operand::Copy). Matching a value twice is therefore
    // VALID — the scrutinee is not consumed. Formerly `edge_use_after_move_in_match`,
    // which asserted a Move semantics the contract does not have; reclassified.
    let source = r#"
    نوع خيار { ب(عدد) }
    
    دالة foo() {
        متغير س = خيار::ب(5);
        طابق س {
            خيار::ب(ع) => {
                // match reads the scrutinee — س is NOT moved here
            }
        }
        // VALID: match does not consume — a second match is a read
        طابق س {
            خيار::ب(ع) => { }
        }
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Match reads the scrutinee; a second match is valid"
    );
}

#[test]
fn edge_use_after_partial_move_field() {
    // Use of moved field should be caught
    let source = r#"
    هيكل بيانات { حقل1: نص حقل2: نص }
    
    دالة foo() {
        متغير ب = بيانات { حقل1: "1" حقل2: "2" };
        متغير م = ب.حقل1;
        اطبع_نص(ب.حقل1); // ERROR: use of moved field
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Use of moved field should be caught");
}

// ============================================================================
// EDGE CASE 2: Double-Free Prevention
// ============================================================================

#[test]
fn edge_double_free_prevention_move() {
    // Moving prevents double-free
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة foo() {
        متغير ب1 = بيانات { قيمة: "نص" };
        متغير ب2 = ب1; // Move - b1 no longer owns
        // Only b2 will be dropped - no double-free
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Move should prevent double-free");
}

#[test]
fn edge_double_free_prevention_function_move() {
    // Moving to function prevents double-free
    let source = r#"
    هيكل بيانات { قيمة: نص }
    دالة يستهلك(ب: بيانات) { }
    
    دالة foo() {
        متغير ب = بيانات { قيمة: "نص" };
        يستهلك(ب); // Move - b no longer owns
        // Only function parameter will be dropped - no double-free
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Function move should prevent double-free");
}

// ============================================================================
// EDGE CASE 3: Dangling References
// ============================================================================

#[test]
fn edge_dangling_reference_basic() {
    // Basic dangling reference should be caught
    let source = r#"
    دالة foo() {
        متغير ب = 0;
        {
            متغير س = 5;
            ب = &س; // ERROR: reference to local variable
        }
        اطبع_عدد(*ب); // ERROR: dangling reference
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Dangling reference should be caught");
}

#[test]
fn edge_dangling_reference_from_function() {
    // Returning reference to local should be caught
    let source = r#"
    دالة يرجع_مرجع() -> &عدد {
        متغير س = 5;
        ارجع &س; // ERROR: return reference to local
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Return reference to local should be caught");
}

#[test]
fn edge_dangling_reference_in_struct() {
    // Storing reference to local in struct
    let source = r#"
    هيكل حامل_مرجع { مرجع: &عدد }
    
    دالة foo() {
        متغير ح = 0;
        {
            متغير س = 5;
            ح = حامل_مرجع { مرجع: &س }; // ERROR: reference to local
        }
        // ح.مرجع is now dangling
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Storing reference to local should be caught");
}

// ============================================================================
// EDGE CASE 4: Borrow Checker Edge Cases
// ============================================================================

#[test]
fn edge_borrow_mut_then_mut() {
    // Two mutable borrows should conflict
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &م س;
        متغير ب2 = &م س; // ERROR: two mutable borrows
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Two mutable borrows should conflict");
}

#[test]
fn edge_borrow_mut_then_shared() {
    // Mutable then shared borrow should conflict
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &م س;
        متغير ب2 = &س; // ERROR: mutable then shared
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Mutable then shared should conflict");
}

#[test]
fn edge_borrow_shared_then_mut() {
    // Shared then mutable borrow should conflict
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &س;
        متغير ب2 = &م س; // ERROR: shared then mutable
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Shared then mutable should conflict");
}

#[test]
fn edge_borrow_while_mutable() {
    // Mutable borrow while variable is borrowed
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب = &م س;
        س = 10; // ERROR: mutate while borrowed
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Mutate while borrowed should conflict");
}

#[test]
fn edge_move_while_borrowed() {
    // Move while borrowed should conflict
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        متغير ب = &س;
        متغير ص = س; // ERROR: move while borrowed
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Move while borrowed should conflict");
}

// ============================================================================
// EDGE CASE 5: Lifetime Edge Cases
// ============================================================================

#[test]
fn edge_lifetime_nll_basic() {
    // NLL: borrow ends at last use
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب = &س;
        اطبع_عدد(*ب); // Last use of b
        س = 10; // OK: borrow ended
    }
    "#;

    let pass = run_ownership_pass_with_spans(source);
    assert!(pass.valid(), "NLL should allow mutation after last use");
}

#[test]
fn edge_lifetime_nll_invalid() {
    // NLL: borrow still active
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب = &س;
        س = 10; // ERROR: borrow still active
        اطبع_عدد(*ب);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Mutation before last use should conflict");
}

#[test]
fn edge_lifetime_nested_scopes() {
    // Lifetime in nested scopes
    let source = r#"
    دالة foo() {
        متغير ب = 0;
        {
            متغير س = 5;
            ب = &س;
        }
        // ERROR: b is dangling
        اطبع_عدد(*ب);
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "Dangling reference across scopes should be caught"
    );
}

// ============================================================================
// EDGE CASE 6: Drop Order Edge Cases
// ============================================================================

#[test]
fn edge_drop_order_struct_fields() {
    // Struct fields dropped in reverse order
    let source = r#"
    هيكل بيانات { حقل1: نص حقل2: نص حقل3: نص }
    
    دالة foo() {
        متغير ب = بيانات { 
            حقل1: "1" 
            حقل2: "2" 
            حقل3: "3" 
        };
        // Drop order: حقل3, حقل2, حقل1
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Struct drop order should be deterministic");
}

#[test]
fn edge_drop_order_nested_structs() {
    // Nested structs dropped correctly
    let source = r#"
    هيكل داخلي { قيمة: نص }
    هيكل خارجي { داخلي: داخلي }
    
    دالة foo() {
        متغير خ = خارجي { 
            داخلي: داخلي { قيمة: "نص" } 
        };
        // Drop order: داخلي.قيمة, داخلي, خارجي
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Nested struct drop order should be deterministic"
    );
}

// ============================================================================
// EDGE CASE 7: Partial Move Edge Cases
// ============================================================================

#[test]
fn edge_partial_move_whole_struct_invalid() {
    // Moving whole struct after partial move should fail
    let source = r#"
    هيكل بيانات { حقل1: نص حقل2: نص }
    
    دالة foo() {
        متغير ب = بيانات { حقل1: "1" حقل2: "2" };
        متغير م = ب.حقل1;
        متغير ب2 = ب; // ERROR: move whole after partial
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Move whole after partial should fail");
}

#[test]
fn edge_partial_move_other_field_valid() {
    // Using other fields after partial move should work
    let source = r#"
    هيكل بيانات { حقل1: نص حقل2: نص }
    
    دالة foo() {
        متغير ب = بيانات { حقل1: "1" حقل2: "2" };
        متغير م = ب.حقل1;
        اطبع_نص(ب.حقل2); // OK: other field still valid
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "Using other fields after partial move should work"
    );
}

// ============================================================================
// EDGE CASE 8: Reassignment Edge Cases
// ============================================================================

#[test]
fn edge_reassign_after_move_valid() {
    // Reassigning after move should work
    let source = r#"
    دالة foo() {
        متغير س = "نص1";
        متغير ص = س;
        س = "نص2"; // Reinitialize
        اطبع_نص(س); // OK: reinitialized
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Reassign after move should work");
}

#[test]
fn edge_reassign_without_move_valid() {
    // Reassigning without move should work
    let source = r#"
    دالة foo() {
        متغير س = 5;
        س = 10; // Reassign
        اطبع_عدد(س); // OK
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Reassign without move should work");
}

// ============================================================================
// EDGE CASE 9: Copy Type Edge Cases
// ============================================================================

#[test]
fn edge_copy_type_after_move() {
    // Copy types can be used after "move"
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ص = س;
        اطبع_عدد(س); // OK: copy type
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Copy type can be used after assignment");
}

#[test]
fn edge_copy_type_in_struct() {
    // Struct with copy type fields, opted into `نسخ_مباشر`
    // (ADR-OWNERSHIP-COPY-AUTHORITY-01, Option C: eligibility from §3.8 fields
    // plus the §4.1 marker; an unmarked all-Copy struct is Move — see
    // `tests/test_ownership_regression.rs::all_copy_struct_without_marker_is_move`).
    let source = r#"
    هيكل بيانات { حقل1: عدد حقل2: عدد }
    تطبيق نسخ_مباشر لـ بيانات { }
    
    دالة foo() {
        متغير ب = بيانات { حقل1: 1 حقل2: 2 };
        متغير ب2 = ب;
        اطبع_عدد(ب.حقل1); // OK: copy type
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "marked struct with copy fields should work: {:?}",
        pass.diagnostics()
    );
}

// ============================================================================
// EDGE CASE 10: Function Parameter Edge Cases
// ============================================================================

#[test]
fn edge_function_param_move() {
    // Function parameter is moved
    let source = r#"
    هيكل بيانات { قيمة: نص }
    دالة يستهلك(ب: بيانات) { }
    
    دالة foo() {
        متغير ب = بيانات { قيمة: "نص" };
        يستهلك(ب);
        // b is moved - cannot use
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Function parameter move should be valid");
}

#[test]
fn edge_function_param_borrow() {
    // Function parameter is borrowed
    let source = r#"
    دالة يقرأ(ب: &عدد) { }
    
    دالة foo() {
        متغير س = 5;
        يقرأ(&س);
        اطبع_عدد(س); // OK: still owned
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Function parameter borrow should be valid");
}

// ============================================================================
// EDGE CASE 11: Return Value Edge Cases
// ============================================================================

#[test]
fn edge_return_move() {
    // Returning moved value
    let source = r#"
    هيكل بيانات { قيمة: نص }
    
    دالة ينتج() -> بيانات {
        متغير ب = بيانات { قيمة: "نص" };
        ارجع ب; // Move out
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Return move should be valid");
}

#[test]
fn edge_return_borrow_invalid() {
    // Returning borrow to local should fail
    let source = r#"
    دالة ينتج_مرجع() -> &عدد {
        متغير س = 5;
        ارجع &س; // ERROR
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(!pass.valid(), "Return borrow to local should fail");
}

// ============================================================================
// EDGE CASE 12: Closure Capture Edge Cases
// ============================================================================

#[test]
fn edge_closure_capture_by_move() {
    // Closure captures by move
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        متغير إغلاق = || {
            اطبع_نص(س); // Captured by move
        };
        // s is moved - cannot use
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Closure capture by move should be valid");
}

#[test]
fn edge_closure_capture_by_borrow() {
    // Closure captures by borrow
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير إغلاق = || {
            اطبع_عدد(س); // Captured by borrow
        };
        اطبع_عدد(س); // OK: still owned
    }
    "#;

    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "Closure capture by borrow should be valid");
}
