//! D2-C1 (`AO-OWNERSHIP-DROP-SCHEDULE-D1`) - `اكسر` / `أكمل` must really exit.
//!
//! The lowering returns a construct's **jump target** instead of a fallthrough
//! continuation when the construct hard-terminates. `lower_if_expression` (and the
//! loop-body continuations) used to treat that target as a continuation and wrote
//! their result assignment + `Goto(merge)` into it, **overwriting the target's own
//! terminator**:
//!
//! * `اذا (ش) { اكسر }` inside a loop made the break jump to the loop-exit block,
//!   whose terminator the `if` had replaced with `Goto(<body continuation>)` -- the
//!   "exit" re-entered the body, so `اكسر` did not exit the loop and the function
//!   never returned (no `Return` block was materialised at all);
//! * a loop whose last body statement is `اكسر` had its exit block's terminator
//!   replaced with `Goto(<condition>)` -- an infinite loop.
//!
//! Both were reachable on the SHIPPING path for programs the gate ACCEPTS (a
//! number-only loop body), i.e. a silent miscompile. This file pins the fix at the
//! MIR level, where the defect lives.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction, Terminator};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;
use std::collections::HashSet;

fn lower(source: &str) -> Vec<MirFunction> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );
    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    assert!(
        analyzer.errors().is_empty(),
        "semantic errors: {:?}",
        analyzer
            .errors()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );
    let mut arena = shahin::semantic_arena::SemanticArena::new();
    let programs = [&program];
    let (funcs, _diag) = generate_mir_from_program(
        &programs[..],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut arena,
    );
    funcs
}

fn block_id_of(term: &Terminator) -> Option<&'static str> {
    match term {
        Terminator::Return { .. } => Some("return"),
        Terminator::Unreachable => Some("unreachable"),
        Terminator::Break { .. } => Some("break"),
        Terminator::Continue { .. } => Some("continue"),
        Terminator::Throw { .. } => Some("throw"),
        _ => None,
    }
}

fn goto_target(term: &Terminator) -> Option<usize> {
    match term {
        Terminator::Goto(t) => Some(*t),
        _ => None,
    }
}

/// The `Break` terminator's target must lead to the function's `Return` by
/// `Goto`-edges only, and that walk must terminate (no cycle back into the loop).
fn assert_break_leads_to_return(func: &MirFunction, label: &str) {
    let break_targets: Vec<usize> = func
        .blocks
        .iter()
        .filter_map(|b| match &b.terminator {
            Terminator::Break { target } => Some(*target),
            _ => None,
        })
        .collect();
    assert!(
        !break_targets.is_empty(),
        "{label}: the fixture must contain a Break terminator"
    );

    let has_return = func
        .blocks
        .iter()
        .any(|b| matches!(b.terminator, Terminator::Return { .. }));
    assert!(
        has_return,
        "{label}: the function must materialise a Return; without one the break target had its \
         terminator overwritten (pre-fix: no Return existed at all)"
    );

    for start in break_targets {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut cur = start;
        let mut reached_return = false;
        loop {
            assert!(
                seen.insert(cur),
                "{label}: following the break target revisits block {cur} -- the exit was turned \
                 into a back edge (infinite loop)"
            );
            let block = func
                .blocks
                .get(cur)
                .unwrap_or_else(|| panic!("{label}: break target block {cur} does not exist"));
            match &block.terminator {
                Terminator::Return { .. } => {
                    reached_return = true;
                    break;
                }
                Terminator::Goto(next) => cur = *next,
                other => {
                    // Anything else (a call continuation, a switch) means the exit
                    // block's terminator is not the one the loop built.
                    panic!(
                        "{label}: the break target chain ends in {:?} at block {cur} instead of \
                         reaching Return",
                        block_id_of(other).unwrap_or("other")
                    );
                }
            }
        }
        assert!(
            reached_return,
            "{label}: the break target must lead to a Return"
        );
    }
}

/// `اذا (...) { اكسر }` inside a `لكل`: the pre-fix exit block was rewired into the
/// loop body, so the function had no `Return` at all.
#[test]
fn d2c1_break_inside_if_reaches_the_function_return() {
    // دالة foo(ن: عدد) { لكل i من 0 الى 2 { اذا (i == ن) { اكسر } اطبع(i) } }
    let src = "\u{62f}\u{627}\u{644}\u{629} foo(\u{646}: \u{639}\u{62f}\u{62f}) {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{627}\u{630}\u{627} (i == \u{646}) { \u{627}\u{643}\u{633}\u{631} }\n        \u{627}\u{637}\u{628}\u{639}(i)\n    }\n}\n";
    let funcs = lower(src);
    assert_eq!(funcs.len(), 1, "one function");
    assert_break_leads_to_return(&funcs[0], "break-in-if");
}

/// `اكسر` as the loop body's LAST statement: the body's returned block is the
/// break target itself, so the pre-fix `body_end -> Goto(condition)` turned the
/// loop exit into a back edge.
#[test]
fn d2c1_break_as_last_body_statement_reaches_the_function_return() {
    // دالة foo() { لكل i من 0 الى 2 { اطبع(i) اكسر } }
    let src = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{627}\u{637}\u{628}\u{639}(i)\n        \u{627}\u{643}\u{633}\u{631}\n    }\n}\n";
    let funcs = lower(src);
    assert_eq!(funcs.len(), 1, "one function");
    assert_break_leads_to_return(&funcs[0], "break-as-last-statement");
}

/// `أكمل` as the loop body's last statement has the same shape (the continue
/// target must not be overwritten by the body-end `Goto`).
#[test]
fn d2c1_continue_as_last_body_statement_keeps_a_well_formed_loop() {
    // دالة foo() { لكل i من 0 الى 2 { اطبع(i) أكمل } }
    let src = "\u{62f}\u{627}\u{644}\u{629} foo() {\n    \u{644}\u{643}\u{644} i \u{645}\u{646} 0 \u{627}\u{644}\u{649} 2 {\n        \u{627}\u{637}\u{628}\u{639}(i)\n        \u{623}\u{643}\u{645}\u{644}\n    }\n}\n";
    let funcs = lower(src);
    assert_eq!(funcs.len(), 1, "one function");
    let func = &funcs[0];
    let has_continue = func
        .blocks
        .iter()
        .any(|b| matches!(b.terminator, Terminator::Continue { .. }));
    assert!(
        has_continue,
        "the fixture must contain a Continue terminator"
    );
    assert!(
        func.blocks
            .iter()
            .any(|b| matches!(b.terminator, Terminator::Return { .. })),
        "the loop must still be able to reach the function's Return"
    );
    // The body-end write must not have produced a self-loop on the continue target.
    for b in &func.blocks {
        if let Terminator::Continue { target } = &b.terminator {
            let target_block = func.blocks.get(*target).expect("continue target exists");
            assert!(
                !matches!(&target_block.terminator, Terminator::Goto(t) if *t == *target),
                "the Continue target must not be a self-loop"
            );
        }
    }
    // A `StorageDead`-only block is fine; what must not happen is a drop of a
    // value that the loop never initialised -- covered by the CLI cells.
    let _ = Instruction::StorageLive(0);
}
