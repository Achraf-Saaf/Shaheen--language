//! Ownership Guard — enforces the frozen ownership contract (spec/04_ownership.md v1.0.0).
//!
//! This module is the **guardrail** for the Ownership Specification Freeze.
//! It verifies every invariant in §10 of the frozen contract:
//!
//!   INV-MEM-01..10  — Memory model invariants
//!   INV-MOVE-01..02 — Move semantics invariants
//!   INV-BORROW-01..06 — Borrowing invariants
//!   INV-NLL-01      — Non-lexical lifetime invariant
//!   INV-CLOSURE-01  — Closure capture invariant
//!   INV-DROP-01     — Drop order invariant
//!
//! Any failure here = certification failure. No deviation from the frozen contract.
//!
//! NOTE: This lives inside the library (not tests/) because integration tests
//! cannot link due to the LLVM dependency. Run with `cargo test --lib ownership_guard`.

#[cfg(test)]
mod tests {
    use crate::intern::{InternPool, SymbolId};
    use crate::ownership_pass::OwnershipPass;
    use crate::source_manager::FileId;
    use std::collections::HashMap;

    /// Runs the ownership pass on a source string and returns the pass result.
    fn run_ownership_pass(source: &str) -> OwnershipPass {
        let id = FileId::new();
        let mut sm = crate::source_manager::SourceManager::new();
        sm.add_file_with_id(
            id,
            std::path::PathBuf::from("guard.sha"),
            source.to_string(),
        );
        let lexer = crate::lexer::Lexer::new(source);
        let mut _session = crate::compiler_session::CompilerSession::default();
        let mut parser = crate::parser::Parser::new(lexer, &mut _session, id);
        let program = parser.parse_program();
        let normalized = crate::normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = crate::intern::SpanTable::new();
        let (arena, root) = {
            struct R<'a>(&'a crate::source_manager::SourceManager);
            impl<'a> crate::convert::SourceSpanResolver for R<'a> {
                fn resolve(
                    &self,
                    span: crate::source_manager::SourceSpan,
                ) -> Option<(usize, usize, usize, usize)> {
                    let file = self.0.get(span.file)?;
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
            crate::convert::convert_program_with_resolver(
                &normalized,
                &mut pool,
                &mut spans,
                &R(&sm),
            )
        };

        let mut sema = crate::semantic_arena::SemanticArena::new();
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
        // R3-B.4: real source spans let the NLL last-use liveness ordering
        // (INV-NLL-01) be expressed in the engine (dummy (0,0) locations cannot).
        pass.set_spans(spans);
        // The same deep-duplicated array-field read predicate the CLI uses.
        pass.set_deep_duplicated_field_reads(sema.deep_duplicated_field_read_nodes(&arena));

        let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
        for i in 0..pool.len() {
            let sym = SymbolId(i);
            let s = pool.get(sym).to_string();
            sym_strs.insert(sym, s);
        }

        pass.run(&arena, root, sym_strs);
        pass
    }

    /// Asserts that the ownership pass accepts (valid) the given source.
    fn assert_valid(source: &str) {
        let pass = run_ownership_pass(source);
        if !pass.valid() {
            eprintln!("DIAGNOSTICS for VALID test failure:");
            for d in pass.diagnostics() {
                eprintln!("  {:?}", d.message);
            }
        }
        assert!(
            pass.valid(),
            "Expected VALID ownership, got INVALID:\n{}",
            source
        );
    }

    /// Asserts that the ownership pass rejects (invalid) the given source.
    fn assert_invalid(source: &str) {
        let pass = run_ownership_pass(source);
        assert!(
            !pass.valid(),
            "Expected INVALID ownership, got VALID:\n{}",
            source
        );
    }

    // ============================================================================
    // INV-MEM-01: No Undefined Behavior
    // ============================================================================

    #[test]
    fn inv_mem_01_no_undefined_behavior() {
        // Simple valid programs must not trigger UB
        assert_valid("دالة foo() { متغير س = 5; }");
        assert_valid("دالة foo() { متغير س = \"نص\"; }");
        assert_valid("دالة foo() { متغير س = صحيح; }");
    }

    // ============================================================================
    // INV-MEM-02: Ownership is Explicit
    // ============================================================================

    #[test]
    fn inv_mem_02_ownership_explicit() {
        // Every value has a single owner — moving transfers ownership
        assert_valid("دالة foo() { متغير أ = \"نص\"; متغير ب = أ; }");
        // Copy types don't transfer ownership
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = أ; اطبع_عدد(أ); }");
    }

    // ============================================================================
    // INV-MEM-03: Borrowing is Safe
    // ============================================================================

    #[test]
    fn inv_mem_03_borrowing_safe() {
        // Shared borrows are safe
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }");
        // Mutable borrows are safe within scope
        assert_valid("دالة foo() { متغير أ = 5; { متغير ب = &mut أ; *ب = 10; } اطبع_عدد(أ); }");
    }

    // ============================================================================
    // INV-MEM-04: Deterministic Destruction
    // ============================================================================

    #[test]
    fn inv_mem_04_deterministic_destruction() {
        // Values dropped in reverse declaration order — no errors
        assert_valid("دالة foo() { متغير أ = \"أول\"; متغير ب = \"ثاني\"; }");
        assert_valid(
            "هيكل شخص { اسم: نص عمر: عدد } دالة foo() { متغير ش = شخص { اسم: \"أ\" عمر: 1 }; }",
        );
    }

    // ============================================================================
    // INV-MEM-05: No Use-After-Move
    // ============================================================================

    #[test]
    fn inv_mem_05_no_use_after_move() {
        // Using a moved value is a compile-time error
        assert_invalid("دالة foo() { متغير أ = \"نص\"; متغير ب = أ; اطبع_نص(أ); }");
        // Copy types are NOT moved — using after "move" is valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = أ; اطبع_عدد(أ); }");
    }

    // ============================================================================
    // INV-MEM-06: No Use-After-Drop
    // ============================================================================

    #[test]
    fn inv_mem_06_no_use_after_drop() {
        // Using a value after its scope ends is a compile-time error
        assert_invalid("دالة foo() { { متغير أ = \"نص\"; } اطبع_نص(أ); }");
    }

    // ============================================================================
    // INV-MEM-07: No Data Races
    // ============================================================================

    #[test]
    fn inv_mem_07_no_data_races() {
        // Two mutable borrows = data race → error
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; متغير ج = &mut أ; }");
        // Mutable + shared borrow = data race → error
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; متغير ج = &أ; }");
        // Multiple shared borrows = safe
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; متغير ج = &أ; }");
    }

    // ============================================================================
    // INV-MEM-08: No Memory Leaks
    // ============================================================================

    #[test]
    fn inv_mem_08_no_memory_leaks() {
        // All allocated memory freed when owner goes out of scope — no errors
        assert_valid("دالة foo() { متغير أ = \"نص\"; }");
        assert_valid("هيكل شخص { اسم: نص } دالة foo() { متغير ش = شخص { اسم: \"أ\" }; }");
    }

    // ============================================================================
    // INV-MEM-09: No Double-Free
    // ============================================================================

    #[test]
    fn inv_mem_09_no_double_free() {
        // Ownership guarantees single drop — moving prevents double-free
        assert_valid("دالة foo() { متغير أ = \"نص\"; متغير ب = أ; }");
        // No manual drop — no double-free possible
        assert_valid("دالة foo() { متغير أ = \"نص\"; }");
    }

    // ============================================================================
    // INV-MEM-10: No Dangling Pointers
    // ============================================================================

    #[test]
    fn inv_mem_10_no_dangling_pointers() {
        // Borrows must not outlive owner
        assert_invalid("دالة foo() { متغير ب = 0; { متغير أ = 5; ب = &أ; } اطبع_عدد(*ب); }");
        // Valid borrow within scope
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }");
    }

    // ============================================================================
    // INV-MOVE-01: Partially-moved struct cannot be moved as a whole
    // ============================================================================

    #[test]
    fn inv_move_01_partial_move_struct() {
        // Moving a field makes that field invalid, but other fields remain usable
        assert_valid("هيكل ملف { معرف: عدد اسم: نص } دالة foo() { متغير م = ملف { معرف: 1 اسم: \"أ\" }; متغير الاسم = م.اسم; اطبع_عدد(م.معرف); }");
        // Using the moved field is an error
        assert_invalid("هيكل ملف { معرف: عدد اسم: نص } دالة foo() { متغير م = ملف { معرف: 1 اسم: \"أ\" }; متغير الاسم = م.اسم; اطبع_نص(م.اسم); }");
        // Moving the whole struct after partial move is an error
        assert_invalid("هيكل ملف { معرف: عدد اسم: نص } دالة foo() { متغير م = ملف { معرف: 1 اسم: \"أ\" }; متغير الاسم = م.اسم; متغير م2 = م; }");
    }

    // ============================================================================
    // INV-MOVE-02: Reassignment of moved var requires re-initialization
    // ============================================================================

    #[test]
    fn inv_move_02_reassignment_after_move() {
        // Re-initializing a moved variable is valid
        assert_valid("دالة foo() { متغير أ = \"أول\"; متغير ب = أ; أ = \"ثاني\"; اطبع_نص(أ); }");
        // Reading a moved variable without re-initialization is an error
        assert_invalid("دالة foo() { متغير أ = \"أول\"; متغير ب = أ; اطبع_نص(أ); }");
    }

    // ============================================================================
    // INV-BORROW-01: One &mut OR many &T at a time
    // ============================================================================

    #[test]
    fn inv_borrow_01_one_mut_or_many_shared() {
        // Many shared borrows — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; متغير ج = &أ; متغير د = &أ; }");
        // One mutable borrow — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; }");
        // Two mutable borrows — invalid
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; متغير ج = &mut أ; }");
    }

    // ============================================================================
    // INV-BORROW-02: Borrows must not outlive owner
    // ============================================================================

    #[test]
    fn inv_borrow_02_borrow_not_outlive_owner() {
        // Borrow outliving owner — invalid
        assert_invalid("دالة foo() { متغير ب = 0; { متغير أ = 5; ب = &أ; } اطبع_عدد(*ب); }");
        // Borrow within owner's scope — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); }");
    }

    // ============================================================================
    // INV-BORROW-03: No move while borrowed
    // ============================================================================

    #[test]
    fn inv_borrow_03_no_move_while_borrowed() {
        // Moving a value while borrowed — invalid
        assert_invalid("دالة foo() { متغير أ = \"نص\"; متغير ب = &أ; متغير ج = أ; }");
        // Moving after borrow ends — valid
        assert_valid(
            "دالة foo() { متغير أ = \"نص\"; { متغير ب = &أ; اطبع_نص(*ب); } متغير ج = أ; }",
        );
    }

    // ============================================================================
    // INV-BORROW-04: No mutation while shared-borrowed
    // ============================================================================

    #[test]
    fn inv_borrow_04_no_mutation_while_shared_borrowed() {
        // Mutating while shared-borrowed — invalid
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &أ; أ = 10; }");
        // Mutating after shared borrow ends — valid
        assert_valid("دالة foo() { متغير أ = 5; { متغير ب = &أ; اطبع_عدد(*ب); } أ = 10; }");
    }

    // ============================================================================
    // INV-BORROW-05: No two &mut simultaneously
    // ============================================================================

    #[test]
    fn inv_borrow_05_no_two_mut_simultaneously() {
        // Two mutable borrows — invalid
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; متغير ج = &mut أ; }");
        // Sequential mutable borrows — valid
        assert_valid("دالة foo() { متغير أ = 5; { متغير ب = &mut أ; *ب = 1; } { متغير ج = &mut أ; *ج = 2; } }");
    }

    // ============================================================================
    // INV-BORROW-06: &mut is exclusive
    // ============================================================================

    #[test]
    fn inv_borrow_06_mut_exclusive() {
        // Mutable + shared borrow — invalid
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; متغير ج = &أ; }");
        // Mutable borrow alone — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &mut أ; *ب = 10; }");
    }

    // ============================================================================
    // INV-NLL-01: Borrow ends at last use
    // ============================================================================

    #[test]
    fn inv_nll_01_borrow_ends_at_last_use() {
        // Borrow ends at last use — mutation after last use is valid
        assert_valid("دالة foo() { متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب); أ = 10; }");
        // Borrow still active — mutation is invalid
        assert_invalid("دالة foo() { متغير أ = 5; متغير ب = &أ; أ = 10; اطبع_عدد(*ب); }");
    }

    // ============================================================================
    // INV-CLOSURE-01: Closure capture follows borrow rules
    // ============================================================================

    #[test]
    fn inv_closure_01_closure_capture() {
        // Closure capturing by reference — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير إغلاق = || { اطبع_عدد(أ) }; }");
        // Closure capturing by mutable reference — valid
        assert_valid("دالة foo() { متغير أ = 5; متغير إغلاق = || { أ = 10 }; }");
        // Closure moving captured variable — valid
        assert_valid("دالة foo() { متغير أ = \"نص\"; متغير إغلاق = || { اطبع_نص(أ) }; }");
    }

    // ============================================================================
    // INV-DROP-01: Drop order is deterministic
    // ============================================================================

    #[test]
    fn inv_drop_01_deterministic_drop() {
        // Struct fields dropped in reverse declaration order — no errors
        assert_valid(
            "هيكل شخص { اسم: نص عمر: عدد } دالة foo() { متغير ش = شخص { اسم: \"أ\" عمر: 1 }; }",
        );
        // Nested structs — no errors
        assert_valid("هيكل شخص { اسم: نص } هيكل شركة { مدير: شخص } دالة foo() { متغير ش = شركة { مدير: شخص { اسم: \"أ\" } }; }");
        // Arrays of structs — no errors
        assert_valid("هيكل شخص { اسم: نص } دالة foo() { متغير مصفوفة = [شخص { اسم: \"أ\" }, شخص { اسم: \"ب\" }]; }");
    }

    // ============================================================================
    // Deep-duplicated array-field reads are value reads, not partial moves
    // ============================================================================

    #[test]
    fn deep_duplicated_array_field_read_does_not_move_the_field() {
        // `م` receives an independent clone of the array (`MirToIr` emits
        // `array_clone` + `shahin_strdup` per element), so the original field
        // is still owned by `س` and may be read again.
        assert_valid(
            "هيكل حاويه { عناصر: مصفوفة<نص> } دالة ف() { متغير س = حاويه { عناصر: [\"أ\", \"ب\"] }; متغير م = س.عناصر; اطبع_نص(س.عناصر[0]); }",
        );
    }

    #[test]
    fn deep_duplicated_array_field_read_can_repeat() {
        assert_valid(
            "هيكل حاويه { عناصر: مصفوفة<نص> } دالة ف() { متغير س = حاويه { عناصر: [\"أ\"] }; متغير م = س.عناصر; متغير ن = س.عناصر; اطبع_نص(ن[0]); }",
        );
    }

    #[test]
    fn non_duplicated_array_field_read_is_still_a_partial_move() {
        // Control: an array whose elements are not deep-duplicable
        // (`Optional<Str>` owns heap) is not a value read, so the move stands
        // and the later read is refused.
        assert_invalid(
            "هيكل حاويه { عناصر: مصفوفة<خيار<نص>> } دالة ف(س: حاويه) { متغير م = س.عناصر; متغير ن = س.عناصر; }",
        );
    }

    // ============================================================================
    // Cross-cutting: Complex ownership scenarios
    // ============================================================================

    #[test]
    fn complex_ownership_scenarios() {
        // Nested struct with move
        assert_valid("هيكل شخص { اسم: نص عمر: عدد } هيكل شركة { مدير: شخص مقر: نص } دالة foo() { متغير ش = شركة { مدير: شخص { اسم: \"أ\" عمر: 1 } مقر: \"ب\" }; متغير ش2 = ش; اطبع_نص(ش2.مدير.اسم); }");
        // Move into function
        assert_valid("هيكل شخص { اسم: نص } دالة يستهلك(ش: شخص) { اطبع_نص(ش.اسم) } دالة foo() { متغير ش = شخص { اسم: \"أ\" }; يستهلك(ش); }");
        // Move into function then use — invalid
        assert_invalid("هيكل شخص { اسم: نص } دالة يستهلك(ش: شخص) { اطبع_نص(ش.اسم) } دالة foo() { متغير ش = شخص { اسم: \"أ\" }; يستهلك(ش); اطبع_نص(ش.اسم); }");
        // Borrow in loop
        assert_valid("دالة foo() { متغير أ = 5; متغير ي = 0; طالما ي < 10 { متغير ب = &أ; اطبع_عدد(*ب); ي = ي + 1; } }");
        // Shadowing
        assert_valid(
            "دالة foo() { متغير أ = 5; إذا صحيح { متغير أ = 10; اطبع_عدد(أ); } اطبع_عدد(أ); }",
        );
    }
}
