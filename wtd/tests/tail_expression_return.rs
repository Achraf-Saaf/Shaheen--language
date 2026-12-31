//! Implicit tail-expression returns on the default (AST → MIR) path.
//!
//! A declared non-Void body whose last statement is an expression returns that
//! expression's value (`{ 5 }`, tail `اذا`/`طابق`, a method body ending in
//! `ذات.قيمة * 2`). The block-as-value model is the same one the `if`/`طابق`
//! arms already use. Before this, the operand was discarded and the only
//! observable behaviour was a fabricated `0`; once that fallback became
//! `E40006`, the missing feature surfaced.
//!
//! A void expression in tail position (a call to `اطبع`) is **not** a value and
//! must keep reporting `E40006` instead of returning the call's continuation
//! operand.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::diagnostic::error_codes;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::mir::{Constant, MirFunction, Operand, Terminator};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

struct Lowered {
    mir: Vec<MirFunction>,
    errors: Vec<(shahin::diagnostic::ErrorCode, String)>,
    /// Canonical `Return`-class move facts the front end recorded for the
    /// program. Lowering installs a tail host for exactly the bodies this count
    /// covers, so a value-returning body needs ≥ 1 and a void body needs 0.
    return_facts: usize,
    /// Every canonical move fact recorded for the program, by class. A branch
    /// arm that hands an owned local to the branch's result is a transfer of the
    /// enclosing host's class, so this is what pins arm coverage.
    fact_classes: Vec<shahin::ownership_gate::MoveTransferClass>,
}

fn lower(source: &str) -> Lowered {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut sema);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    let programs = [&program];
    let _ = sema.materialize_move_facts_ast(&programs[..]);
    sema.materialize_borrow_facts_ast(&programs[..]);

    let return_facts = sema
        .move_facts
        .iter()
        .filter(|fact| matches!(fact.kind, shahin::ownership_gate::MoveTransferClass::Return))
        .count();
    let fact_classes: Vec<shahin::ownership_gate::MoveTransferClass> =
        sema.move_facts.iter().map(|fact| fact.kind).collect();

    let structs_view = sema.iter_structs_legacy().into_iter().collect();
    let enums_view = sema.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let errors = collector
        .diagnostics()
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    Lowered {
        mir,
        errors,
        return_facts,
        fact_classes,
    }
}

/// How many canonical facts of one class the front end recorded.
fn fact_count(lowered: &Lowered, class: shahin::ownership_gate::MoveTransferClass) -> usize {
    lowered.fact_classes.iter().filter(|k| **k == class).count()
}

/// The F-MOVE2 invariant over one frame: no `Drop(L)` may sit at or before an
/// instruction that still uses `L`. A branch arm whose scope-exit sweep destroys
/// the local the branch result then reads is exactly this shape.
fn drops_follow_their_last_use(mir: &MirFunction) -> bool {
    use shahin::mir::Instruction;
    for block in &mir.blocks {
        for (i, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Drop(place, _) = instr {
                if place.is_simple()
                    && block.instructions[i + 1..]
                        .iter()
                        .any(|later| instr_uses_local(later, place.local()))
                {
                    return false;
                }
            }
        }
    }
    true
}

fn instr_uses_local(instr: &shahin::mir::Instruction, local: usize) -> bool {
    use shahin::mir::{Instruction, Operand, Rvalue};
    let uses = |op: &Operand| match op {
        Operand::Copy(_, place) | Operand::Move(_, place) => place.local() == local,
        Operand::Constant(_, _) => false,
    };
    match instr {
        Instruction::Assign(_, rvalue) => match rvalue {
            Rvalue::Use(_, op) => uses(op),
            Rvalue::BinaryOp(_, _, left, right) => uses(left) || uses(right),
            Rvalue::Borrow(_, _, place) => place.local() == local,
            Rvalue::FieldAccess { object, .. } => uses(object),
            _ => false,
        },
        _ => false,
    }
}

fn has_missing_return(lowered: &Lowered) -> bool {
    lowered
        .errors
        .iter()
        .any(|(code, _)| *code == error_codes::MIR_MISSING_RETURN)
}

fn returns_a_value(lowered: &Lowered) -> bool {
    lowered.mir.iter().any(|f| {
        f.blocks
            .iter()
            .any(|b| matches!(&b.terminator, Terminator::Return { value: Some(_) }))
    })
}

#[test]
fn a_tail_literal_is_returned() {
    let lowered = lower(
        r#"
دالة f() -> عدد {
    5
}
دالة main() {
    اطبع(f())
}
"#,
    );
    assert!(
        !has_missing_return(&lowered),
        "a trailing literal is the function's value, got {:?}",
        lowered.errors
    );
    let literal_returned = lowered.mir.iter().any(|f| {
        f.blocks.iter().any(|b| {
            matches!(
                &b.terminator,
                Terminator::Return {
                    value: Some(Operand::Constant(_, Constant::Int(5)))
                }
            )
        })
    });
    assert!(
        literal_returned,
        "the tail literal must be the Return operand, mir = {:#?}",
        lowered.mir
    );
}

#[test]
fn a_tail_if_expression_is_returned() {
    let lowered = lower(
        r#"
دالة g(س: عدد) -> عدد {
    اذا (س > 0) { 1 } والا { 2 }
}
دالة main() {
    اطبع(g(1))
}
"#,
    );
    assert!(
        !has_missing_return(&lowered),
        "an `if`-expression body returns its branch value, got {:?}",
        lowered.errors
    );
    assert!(
        returns_a_value(&lowered),
        "the tail `if` must produce a Return operand"
    );
}

#[test]
fn a_method_tail_expression_is_returned() {
    let lowered = lower(
        r#"
هيكل ص {
    قيمة: عدد
    دالة اقرأ(&ذات) -> عدد {
        ذات.قيمة * 2
    }
}
دالة main() {
    متغير ك = ص { قيمة: 21 }
    اطبع(ك.اقرأ())
}
"#,
    );
    assert!(
        !has_missing_return(&lowered),
        "a method body ending in an expression returns it, got {:?}",
        lowered.errors
    );
    assert!(
        returns_a_value(&lowered),
        "the method's tail expression must produce a Return operand"
    );
}

#[test]
fn a_tail_struct_expression_is_returned() {
    let lowered = lower(
        r#"
هيكل نقطة {
    س: عدد
    ص: عدد
    دالة جديد() -> نقطة {
        نقطة { س: 3, ص: 4 }
    }
}
دالة main() {
    متغير ن = نقطة.جديد()
    اطبع(ن.س + ن.ص)
}
"#,
    );
    assert!(
        !has_missing_return(&lowered),
        "a struct literal in tail position is the returned value, got {:?}",
        lowered.errors
    );
    assert!(
        returns_a_value(&lowered),
        "the tail struct literal must produce a Return operand"
    );
}

#[test]
fn a_void_tail_expression_is_not_a_value() {
    let lowered = lower(
        r#"
دالة f() -> عدد {
    اطبع(1)
}
دالة main() {
    اطبع(f())
}
"#,
    );
    assert!(
        has_missing_return(&lowered),
        "a void call in tail position yields no value and must stay E40006, got {:?}",
        lowered.errors
    );
}

// ── ownership of the tail value (continuation 52) ───────────────────────────
//
// A body's trailing expression is the function's value, so it is a `Return`
// host like `ارجع <expr>`. Before the tail was routed through the consuming
// door, a tail naming an owned local was handed over as a `Copy` while the
// block's scope-exit sweep still destroyed that local: the caller received a
// dangling handle (measured: `مصفوفة_طول` read back `0`) and the Gate reported
// `Accept` — a double release hidden behind a `Copy`.

/// Count the `Drop` instructions emitted for one local across a function.
fn drop_count_for(mir: &MirFunction, local: usize) -> usize {
    mir.blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .filter(|ins| matches!(ins, shahin::mir::Instruction::Drop(p, _) if p.local() == local))
        .count()
}

#[test]
fn a_tail_owned_local_is_returned_as_a_move_and_dropped_once() {
    let lowered = lower(
        r#"
دالة ف() -> مصفوفة<عدد> {
    متغير ص = [1, 2, 3]
    ص
}
دالة main() {
    متغير س = ف()
    اطبع(مصفوفة_طول(س))
}
"#,
    );
    assert!(
        !has_missing_return(&lowered),
        "a tail local of a value-returning function is a return value, got {:?}",
        lowered.errors
    );
    let moved = lowered.mir.iter().find_map(|f| {
        f.blocks.iter().find_map(|b| match &b.terminator {
            Terminator::Return {
                value: Some(Operand::Move(_, p)),
            } => Some((f.name.clone().unwrap_or_default(), p.local())),
            _ => None,
        })
    });
    let (fname, local) = moved.expect("the tail local must be returned as Operand::Move");
    assert_eq!(
        drop_count_for(
            lowered
                .mir
                .iter()
                .find(|f| f.name.as_deref() == Some(fname.as_str()))
                .unwrap(),
            local
        ),
        0,
        "the transferred local must not be destroyed in the frame that returns it"
    );
    let records = lowered
        .mir
        .iter()
        .find(|f| f.name.as_deref() == Some(fname.as_str()))
        .map(|f| f.move_records.len())
        .unwrap_or(0);
    assert!(
        records >= 1,
        "the transfer needs a carrier move record, got {records}"
    );
}

#[test]
fn a_method_body_tail_transfer_is_backed_by_a_canonical_fact() {
    // A method body is a function body: `هيكل` methods are lowered by the same
    // machinery and their trailing place is a `Return` host like any other.
    // Before the walk covered method bodies (continuation 52) the transfer had
    // no canonical fact, so lowering refused it with `E40008`; the refusal was
    // correct behaviour over a coverage hole, not the answer for the program.
    let lowered = lower(
        r#"
هيكل صندوق {
    قيمة: عدد
    دالة خذ() -> مصفوفة<عدد> {
        متغير ص = [1, 2, 3]
        ص
    }
}
دالة main() {
    متغير ب = صندوق { قيمة: 1 }
    متغير س = ب.خذ()
    اطبع(مصفوفة_طول(س))
}
"#,
    );
    assert!(
        lowered.return_facts >= 1,
        "a method-body tail must be backed by a canonical `Return` fact, got {}",
        lowered.return_facts
    );
    assert!(
        !lowered
            .errors
            .iter()
            .any(|(code, _)| *code == error_codes::MIR_TAIL_RETURN_NOT_TRANSFERRED),
        "a covered method body must not report E40008, got {:?}",
        lowered.errors
    );
    let frame = lowered
        .mir
        .iter()
        .find(|f| {
            f.blocks.iter().any(|b| {
                matches!(
                    &b.terminator,
                    Terminator::Return {
                        value: Some(Operand::Move(_, _))
                    }
                )
            })
        })
        .expect("the method frame returns the tail local as a move");
    let local = frame
        .blocks
        .iter()
        .find_map(|b| match &b.terminator {
            Terminator::Return {
                value: Some(Operand::Move(_, p)),
            } => Some(p.local()),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        drop_count_for(frame, local),
        0,
        "the frame that returns a method-body tail must not also destroy it"
    );
}

#[test]
fn an_impl_method_body_tail_transfer_is_backed_by_a_canonical_fact() {
    // `تنفيذ` methods reach the walk as plain `FunctionStatement`s whose first
    // parameter is the receiver `ذات` — caller memory, so the receiver itself
    // still cannot be transferred out, while the body's own local can.
    let lowered = lower(
        r#"
هيكل صندوق {
    قيمة: عدد
}
تنفيذ صندوق {
    دالة خذ(ذات) -> مصفوفة<عدد> {
        متغير ص = [1, 2, 3]
        ص
    }
}
دالة main() {
    متغير ب = صندوق { قيمة: 1 }
    متغير س = ب.خذ()
    اطبع(مصفوفة_طول(س))
}
"#,
    );
    assert!(
        lowered.return_facts >= 1,
        "a `تنفيذ` method tail must be backed by a canonical `Return` fact, got {}",
        lowered.return_facts
    );
    assert!(
        !lowered
            .errors
            .iter()
            .any(|(code, _)| *code == error_codes::MIR_TAIL_RETURN_NOT_TRANSFERRED),
        "a covered `تنفيذ` body must not report E40008, got {:?}",
        lowered.errors
    );
}

#[test]
fn a_receiver_is_not_a_transfer_source() {
    // Coverage must not widen what may leave a frame: `ذات` is caller memory
    // (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01), so a body that hands the receiver's
    // own storage to the caller still gets no `Return` fact for it.
    let lowered = lower(
        r#"
هيكل صندوق {
    قيمة: مصفوفة<عدد>
}
تنفيذ صندوق {
    دالة خذ(ذات) -> مصفوفة<عدد> {
        ذات.قيمة
    }
}
دالة main() {
    متغير ب = صندوق { قيمة: [1, 2] }
    اطبع(مصفوفة_طول(ب.خذ()))
}
"#,
    );
    assert_eq!(
        lowered.return_facts, 0,
        "a projection through the receiver records no canonical transfer"
    );
}

#[test]
fn a_void_body_does_not_take_a_tail_host() {
    // An omitted `->` is canonically Void (M1-ABI-AUTHORITY A.2): the trailing
    // expression is a plain read, destroyed at scope exit as before, with no
    // transfer diagnostic.
    let lowered = lower(
        r#"
دالة ف() {
    متغير ص = [1, 2, 3]
    ص
}
دالة main() {
    ف()
}
"#,
    );
    assert!(
        lowered.errors.is_empty(),
        "a void body takes no tail host and must stay clean, got {:?}",
        lowered.errors
    );
    assert_eq!(
        lowered.return_facts, 0,
        "a body that transfers nothing must carry no `Return` fact"
    );
}

#[test]
fn an_explicit_void_annotation_is_not_a_value_return() {
    // The tail host is installed by the *return-type* rule, not by the presence
    // of an annotation. An explicit `-> فراغ` is `Void` exactly like an omitted
    // one, so the front end must not record a `Return` fact for its trailing
    // expression: measured before this rule, the fact existed with no carrier
    // move record behind it and the gate rejected the program with
    // `OGA-DROP-MISSING-DROP`.
    let lowered = lower(
        r#"
دالة ف() -> فراغ {
    متغير ص = [1, 2, 3]
    ص
}
دالة main() {
    ف()
    اطبع(1)
}
"#,
    );
    assert_eq!(
        lowered.return_facts, 0,
        "an explicit `-> فراغ` body must carry no `Return` fact"
    );
    assert!(
        lowered.errors.is_empty(),
        "a `-> فراغ` body is a void body: no tail return, no transfer diagnostic, got {:?}",
        lowered.errors
    );
    let destroyed_in_frame = lowered.mir.iter().any(|f| {
        f.blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .any(|ins| matches!(ins, shahin::mir::Instruction::Drop(_, _)))
    });
    assert!(
        destroyed_in_frame,
        "the tail local stays owned and must be destroyed by its own frame"
    );
}

#[test]
fn a_declared_value_return_installs_the_tail_host() {
    // The positive half of the same rule: a declared non-Void return makes the
    // trailing place a `Return` host, which is what lets the carrier lower it as
    // a move instead of leaving a `Copy` of a local the block destroys.
    let lowered = lower(
        r#"
دالة ف() -> مصفوفة<عدد> {
    متغير ص = [1, 2, 3]
    ص
}
دالة main() {
    متغير س = ف()
    اطبع(مصفوفة_طول(س))
}
"#,
    );
    assert!(
        lowered.return_facts >= 1,
        "a value-returning tail must be backed by a canonical `Return` fact, got {}",
        lowered.return_facts
    );
}
