//! R4 gate tests (RFC `docs/compiler/r4-0-gap-analysis.md` §6).
//!
//! Each gap ships RED gate tests here first (they must fail before the fix),
//! then turn GREEN after it. Every fix step also re-runs the full ownership
//! regression suites (r3b, r3b6, ownership_*, --lib).

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let parse_errors = parser.errors().clone();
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
    // Gate hygiene: a program that failed to parse is NOT valid — otherwise a
    // malformed test source could silently "pass" (false green).
    if !parse_errors.is_empty() {
        pass.ctx.valid = false;
    }
    pass
}

// ============================================================================
// R1 — return double-visit (F-OWN-002)
// ============================================================================

#[test]
fn return_copy_identifier() {
    // Returning a Copy-type identifier is a read (copy-out), NOT a move:
    // the value is copied, the source stays usable. Must be valid.
    let source = r#"
    دالة احصل() -> عدد {
        متغير ب = 5;
        ارجع ب;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "return of a Copy identifier must be valid");
}

#[test]
fn return_generic_param_identifier() {
    // Generic parameter returned by identifier: one move out of the
    // parameter, no re-read (UseAfterMove). Must be valid.
    let source = r#"
    دالة يعالج<ت>(قيمة: ت) -> ت {
        ارجع قيمة;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "return of a generic param identifier must be valid"
    );
}

// ============================================================================
// R5 — reference escaping the function scope (E0515)
// ============================================================================

#[test]
fn return_local_ref_invalid() {
    // Returning a reference to a function-local variable dangles when the
    // function returns (E0515). Must be INVALID.
    let source = r#"
    دالة يرجع_مرجع() -> &عدد {
        متغير س = 5;
        ارجع &س;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "return of a local reference must be rejected"
    );
}

#[test]
fn return_ref_param_valid() {
    // Returning a reference derived from a parameter is NOT an escape: the
    // parameter lives in the caller. Must remain VALID (no false rejection).
    let source = r#"
    دالة يمرر(قيمة: &عدد) -> &عدد {
        ارجع &قيمة;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "returning a reference to a parameter must stay valid"
    );
}

// ============================================================================
// R6 — reference stored in a holder escaping its scope
// ============================================================================

#[test]
fn ref_holder_scope_exit() {
    // A holder declared in an outer scope must not reference a variable
    // declared in an inner scope that is now exiting (E0597). Must be INVALID.
    let source = r#"
    دالة foo() {
        متغير ب = 0;
        {
            متغير س = 5;
            ب = &س;
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "outer holder referencing an exiting-scope local must be rejected"
    );
}

#[test]
fn struct_ref_escape_scope() {
    // Storing a reference to an inner-scope local inside a struct that lives
    // in an outer scope dangles when the inner scope exits. Must be INVALID.
    let source = r#"
    هيكل حامل_مرجع { مرجع: &عدد }

    دالة foo() {
        متغير ح = 0;
        {
            متغير س = 5;
            ح = حامل_مرجع { مرجع: &س };
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "struct holding a reference to an exiting-scope local must be rejected"
    );
}

// ============================================================================
// R2 — `&م` short form must lex as a mutable reference (MutRef)
// ============================================================================

#[test]
fn mut_borrow_short_conflict() {
    // `&م س` is the short form of `&متحرك س`: two overlapping mutable borrows
    // must conflict. Must be INVALID.
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &م س;
        متغير ب2 = &م س;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "two short-form mutable borrows must conflict"
    );
}

#[test]
fn mut_borrow_short_then_mutate() {
    // Writing to a variable while a short-form mutable borrow is live must be
    // rejected (MutateWhileBorrowed). Must be INVALID.
    let source = r#"
    دالة foo() {
        متغير س = 5;
        متغير ب1 = &م س;
        س = 10;
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "mutation during a short-form mutable borrow must be rejected"
    );
}

// ============================================================================
// R3 — struct of all-Copy fields is Copy (§3.8)
// ============================================================================

#[test]
fn struct_of_copy_fields_copy() {
    // A struct whose fields are all Copy types is Copy-ELIGIBLE (§3.8) and, with
    // the `نسخ_مباشر` opt-in (§4.1), is Copy: assigning it copies and the source
    // stays usable. Must be VALID.
    //
    // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C, ACCEPTED 2026-10-30) rules that
    // structural eligibility alone is NOT enough — `all_copy_struct_without_marker_is_move`
    // in `tests/test_ownership_regression.rs` pins the unmarked case as Move on
    // both paths. The pre-ADR version of this cell asserted Option A (eligibility
    // alone), which the ruling superseded; the marker line is what the ruling
    // requires for the behaviour this cell is about.
    let source = r#"
    هيكل بيانات { حقل1: عدد حقل2: عدد }
    تطبيق نسخ_مباشر لـ بيانات { }

    دالة foo() {
        متغير ب = بيانات { حقل1: 1 حقل2: 2 };
        متغير ب2 = ب;
        اطبع_عدد(ب.حقل1);
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "marked struct of all-Copy fields must be Copy (usable after copy): {:?}",
        pass.diagnostics()
    );
}

#[test]
fn nested_struct_of_copy_copy() {
    // Copy-ness derives through nesting: a struct wrapping another Copy struct is
    // itself Copy-eligible, and with the marker it copies. Must be VALID.
    // (Option C: the marker is required on every struct that must copy — see
    // `struct_of_copy_fields_copy` above.)
    let source = r#"
    هيكل نقطة { س: عدد ص: عدد }
    هيكل مقطع { بداية: نقطة نهاية: نقطة }
    تطبيق نسخ_مباشر لـ نقطة { }
    تطبيق نسخ_مباشر لـ مقطع { }

    دالة foo() {
        متغير م = مقطع { بداية: نقطة { س: 1 ص: 2 } نهاية: نقطة { س: 3 ص: 4 } };
        متغير م2 = م;
        اطبع_عدد(م.بداية.س);
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "nested marked struct of all-Copy fields must be Copy: {:?}",
        pass.diagnostics()
    );
}

// ============================================================================
// R4-B — enum match constructor patterns (`نوع::متغير` / `نوع::متغير(حقول)`)
// ============================================================================

#[test]
fn enum_match_constructor_pattern_valid() {
    // R4-B: match arms with constructor patterns (`خيار::ب(ع)` tuple variant
    // and `خيار::ج` unit variant) must parse and analyze. Previously the
    // parser treated `نوع::متغير` patterns as identifier chains, so these
    // matched arms never existed in the arena. Must be VALID.
    let source = r#"
    نوع خيار<ت> { ب(ت) ج }

    دالة foo() {
        متغير قيمة = خيار::ب(5);
        طابق قيمة {
            خيار::ب(ع) => {
                متغير ص = ع;
            }
            خيار::ج => {
                متغير ك = 0;
            }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "match with enum constructor patterns must be valid"
    );
}

#[test]
fn enum_match_tuple_pattern_valid() {
    // R4-B: two-parameter tuple constructor patterns bind and analyze cleanly
    // (uses the corrected `نوع` keyword — `تعداد` is not a keyword).
    let source = r#"
    نوع نتيجة_ق<ت, خ> { نجح(ت) فشل(خ) }

    دالة foo() {
        متغير ن = نتيجة_ق::نجح(5);
        طابق ن {
            نتيجة_ق::نجح(ع) => {
                متغير ص = ع;
            }
            نتيجة_ق::فشل(س) => {
                متغير خ = س;
            }
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(pass.valid(), "tuple constructor pattern must be valid");
}

// ============================================================================
// R7 — path-sensitive conditional moves
// ============================================================================

#[test]
fn if_else_conditional_move_valid() {
    // R7: a move along ONE branch must not leak into the analysis of the
    // OTHER branch. `س` is moved only in the then-branch; the else-branch
    // moves it into `ك` starting from the pre-branch state. The old linear
    // walk analyzed the else against the then-branch's final state and
    // reported a false UseAfterMove. Must be VALID.
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
        } وإلا {
            متغير ك = س;
        }
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        pass.valid(),
        "moves along exclusive branches must not leak into each other"
    );
}

#[test]
fn nested_branch_move_valid() {
    // R7: nested conditionals — moves along nested exclusive paths are
    // analyzed per-path (snapshot per branch, joined at each if). Must be
    // VALID.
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
    assert!(pass.valid(), "nested conditional moves must be valid");
}

#[test]
fn if_else_conditional_move_use_after_invalid() {
    // R7: a variable moved along BOTH branches is treated as moved after the
    // if — using it afterwards is a UseAfterMove. Must be INVALID.
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
        } وإلا {
            متغير ك = س;
        }
        اطبع_نص(س);
    }
    "#;
    let pass = run_ownership_pass(source);
    assert!(
        !pass.valid(),
        "use of a conditionally-moved variable must be rejected"
    );
}
