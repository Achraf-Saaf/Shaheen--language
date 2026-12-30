// B3H (#68 full Form 3, shifted length) -- gate controls.
//
// PREREGISTRATION_B3H (frozen sha f7ae2240...) section 3: ten binding controls
// for the shift-adjusted length proof on the single terminal authority
// (`OwnershipForward::evaluate`) with synthetic shipping MIR:
//   * a left `remove_at` that definitely executes exactly once between the
//     allocation and the store shortens the proven length (D29), and the
//     bounds check then uses the TRACKED box index (D30), so the store stays
//     Satisfied instead of Unavailable and no stale-index Reject appears;
//   * `remove_at` at the tracked index is orphaned (Unavailable), a shift that
//     may not run (side branch), an index that cannot be tracked, a loop and a
//     live container borrow all stay fail-closed;
//   * counters stay honest and the shadow stays non-authoritative.
//
// NOTE (declared evidence limit): source lowering emits neither the shifts nor
// `remove_drop`, so these gate-level synthetic-MIR witnesses are the binding
// evidence. No end-to-end source witness is claimed.
//
// Review addendum R1-R5 (PREREGISTRATION_B3H_REVIEW_ADDENDUM.md): controls 8 and
// 9 are STRENGTHENED in place (no new control functions, no weakened assertion):
// a re-entrant shift outside the window, a moved root and an i64-ceiling index
// all stay fail-closed.

use std::collections::HashMap;

use shahin::mir::{
    BorrowData, BorrowKind, BorrowOrigin, Constant, Instruction, Location, MirFunction, Mutability,
    Operand, Place, ProjectedFieldStoreFact, Projection, Rvalue, Terminator,
};
use shahin::ownership_gate::{
    projected_store_shadow_report, CanonicalBorrowTable, CanonicalMoveTable, GateReport,
    GateVerdict, ObligationStatus, ObligationVerdict, OwnershipForward, OwnershipInput,
    OGA_ELEMENT_BORROW_CONFLICT, OGA_ELEMENT_EVIDENCE_GAP, OGA_ELEMENT_HANDLE_INVALIDATED,
};
use shahin::type_id::{make_compiler_type_id, CompilerTypeId};
use shahin::type_properties::TypePropertyMap;

fn tid() -> CompilerTypeId {
    make_compiler_type_id(0)
}
fn place(local: usize) -> Place {
    Place::Local {
        local,
        projection: vec![],
    }
}
fn proj(local: usize, path: &[Projection]) -> Place {
    Place::Local {
        local,
        projection: path.to_vec(),
    }
}
fn copy(local: usize) -> Operand {
    Operand::Copy(tid(), place(local))
}
fn int(value: i64) -> Operand {
    Operand::Constant(tid(), Constant::Int(value))
}
fn drop_cb() -> Operand {
    Operand::Constant(tid(), Constant::String("__drop_element".into()))
}
fn f0() -> Projection {
    Projection::Field(0)
}
fn call(symbol: &str, args: Vec<Operand>, dest: Place, target: usize) -> Terminator {
    Terminator::Call {
        func: Operand::Constant(tid(), Constant::String(symbol.into())),
        args,
        destination: Some((dest, target)),
        target,
        unwind: target,
        return_type: Some(tid()),
    }
}
fn goto(target: usize) -> Terminator {
    Terminator::Goto(target)
}
fn ret() -> Terminator {
    Terminator::Return { value: None }
}

fn new_fn(locals: usize, blocks: usize) -> MirFunction {
    let mut mir = MirFunction::new();
    for _ in 0..locals {
        mir.add_local(tid(), Mutability::Mutable, None);
    }
    for _ in 0..blocks {
        mir.add_block();
    }
    mir
}

fn fact(index: i64, block: usize) -> ProjectedFieldStoreFact {
    ProjectedFieldStoreFact {
        producer_symbol: "shahin_array_element_box".into(),
        container: copy(0),
        container_is_addressable: true,
        index: int(index),
        handle_local: 2,
        producer_block: 1,
        location: Location {
            block,
            statement: 0,
        },
        field_path: vec![f0()],
        chain_note: None,
    }
}

fn input() -> OwnershipInput {
    OwnershipInput {
        type_props: TypePropertyMap::new(),
        receiver_kinds: HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(CanonicalBorrowTable::default()),
        canonical_move: Some(CanonicalMoveTable {
            materialized: true,
            ..Default::default()
        }),
    },
        front_end_ownership_error: false,
}

fn evaluate(mir: &MirFunction) -> GateReport {
    OwnershipForward::new(input()).evaluate(std::slice::from_ref(mir))
}

fn elem(report: &GateReport) -> &ObligationVerdict {
    report
        .obligations
        .iter()
        .find(|o| o.code == OGA_ELEMENT_BORROW_CONFLICT)
        .expect("the element obligation must be emitted for a form-2 candidate function")
}

fn f2(reason: &str, key: &str) -> usize {
    let tail = reason
        .split("form2 ")
        .nth(1)
        .unwrap_or_else(|| panic!("no form2 section: {reason}"));
    for tok in tail.split_whitespace() {
        if let Some(v) = tok.strip_prefix(&format!("{key}=")) {
            return v.parse().unwrap_or_else(|_| panic!("bad counter {tok}"));
        }
    }
    panic!("counter {key} not found in {reason}");
}

fn assert_counters_honest(reason: &str) {
    let candidates = f2(reason, "candidates");
    let checked = f2(reason, "checked");
    let validated = f2(reason, "validated");
    let unavailable = f2(reason, "unavailable");
    let violations = f2(reason, "violations");
    let vacates = f2(reason, "vacates");
    assert_eq!(
        checked,
        validated + unavailable + violations,
        "HB3H-10: {reason}"
    );
    assert!(checked <= candidates, "HB3H-10: {reason}");
    assert!(vacates <= validated, "HB3H-10: {reason}");
}

fn diag_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

fn store_at(
    mut mir: MirFunction,
    store_block: usize,
    record: ProjectedFieldStoreFact,
) -> MirFunction {
    mir.blocks[store_block]
        .instructions
        .push(Instruction::Assign(
            proj(2, &[f0()]),
            Rvalue::Use(tid(), int(1)),
        ));
    mir.blocks[store_block].terminator = ret();
    mir.projected_field_store_facts.push(record);
    mir
}

fn finish_store(mir: MirFunction, store_block: usize, index: i64) -> MirFunction {
    store_at(mir, store_block, fact(index, store_block))
}

// array_new(len) -> element_box(index) -> one call per effect -> store.
fn with_effects(length: i64, index: i64, effects: &[(&str, Vec<Operand>)]) -> MirFunction {
    let n = effects.len();
    let mut mir = new_fn(6, 3 + n);
    mir.blocks[0].terminator = call("shahin_array_new", vec![int(length)], place(0), 1);
    mir.blocks[1].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), int(index)],
        place(2),
        2,
    );
    for (offset, (symbol, args)) in effects.iter().enumerate() {
        let block = 2 + offset;
        mir.blocks[block].terminator = call(symbol, args.clone(), place(5), block + 1);
    }
    finish_store(mir, 2 + n, index)
}

// array_new(len) -> one effect -> element_box(index) -> store. The effect runs
// BEFORE the producer, so the identity window never inspects it.
fn store_with_effect_before_producer(
    length: i64,
    index: i64,
    symbol: &str,
    args: Vec<Operand>,
) -> MirFunction {
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = call("shahin_array_new", vec![int(length)], place(0), 1);
    mir.blocks[1].terminator = call(symbol, args, place(5), 2);
    mir.blocks[2].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), int(index)],
        place(2),
        3,
    );
    let mut record = fact(index, 3);
    record.producer_block = 2;
    store_at(mir, 3, record)
}

fn assert_stable(length: i64, index: i64, effects: &[(&str, Vec<Operand>)]) {
    let report = evaluate(&with_effects(length, index, effects));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Satisfied,
        "{effects:?}: {} {:?}",
        e.reason,
        report.diagnostics
    );
    assert_eq!(f2(&e.reason, "validated"), 1, "{effects:?}");
    assert_eq!(f2(&e.reason, "unavailable"), 0, "{effects:?}");
    assert_eq!(f2(&e.reason, "violations"), 0, "{effects:?}");
    assert_eq!(f2(&e.reason, "vacates"), 0, "{effects:?}");
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Accept, "{effects:?}");
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP),
        "{effects:?}: a proven window must raise no gap: {:?}",
        report.diagnostics
    );
}

fn assert_unavailable_effects(length: i64, index: i64, effects: &[(&str, Vec<Operand>)]) {
    assert_unavailable(&with_effects(length, index, effects));
}

fn assert_unavailable(mir: &MirFunction) {
    let report = evaluate(mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "{}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0, "{}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 0, "{}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept, "{}", e.reason);
}

// ---- 1/2/3. a definitely-executed left shift shortens the proven length ----
#[test]
fn b3h_01_remove_before_the_index_is_stable() {
    assert_stable(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(0)])]);
}

#[test]
fn b3h_02_two_removes_keep_the_tracked_index_in_bounds() {
    // L=4 -> 2, the box moves 2 -> 0: the stale fact index 2 would be OOB, the
    // tracked index 0 is not. No false Reject.
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
        ],
    );
}

#[test]
fn b3h_03_remove_after_the_index_is_stable() {
    assert_stable(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(3)])]);
}

// ---- 4/5. removing the tracked slot itself is orphaned --------------------
#[test]
fn b3h_04_remove_at_the_tracked_index_stays_unavailable() {
    assert_unavailable_effects(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(2)])]);
    assert_unavailable_effects(2, 0, &[("shahin_array_remove_at", vec![copy(0), int(0)])]);
}

// ---- 5. orphan detection follows the TRACKED index, not the stale one -----
#[test]
fn b3h_05_remove_at_the_shifted_tracked_index_is_orphaned() {
    // fact index 2, insert_at(0) moves the box to slot 3; remove_at(3) discards
    // exactly that descriptor without destroying it.
    assert_unavailable_effects(
        4,
        2,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            ("shahin_array_remove_at", vec![copy(0), int(3)]),
        ],
    );
}

// ---- 6/7. insert and remove compose; the tracked index follows ------------
#[test]
fn b3h_06_insert_then_remove_keeps_the_handle_stable() {
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            ("shahin_array_remove_at", vec![copy(0), int(1)]),
        ],
    );
}

#[test]
fn b3h_07_remove_then_insert_keeps_the_handle_stable() {
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
        ],
    );
}

// ---- 8. untrackable shifts stay fail-closed ------------------------------
#[test]
fn b3h_08_symbolic_or_foreign_shift_stays_unavailable() {
    // A simple-local index cannot be adjusted across a shift.
    assert_unavailable_effects(4, 2, &[("shahin_array_remove_at", vec![copy(0), copy(3)])]);
    // A shift on a different place is never the same container.
    assert_unavailable_effects(4, 2, &[("shahin_array_remove_at", vec![copy(1), int(0)])]);
    // A negative index is not the canonical runtime shape.
    assert_unavailable_effects(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(-1)])]);
    // Review R3: a MOVED root is consumed, not borrowed, so a growth call is not
    // a length-preserving witness. Before the review it was tolerated, kept the
    // stale length and turned a dangling root into Satisfied.
    assert_unavailable(&store_with_effect_before_producer(
        4,
        3,
        "shahin_array_push",
        vec![Operand::Move(tid(), place(0)), int(5)],
    ));
    // Review R4: an index at the i64 ceiling cannot be shifted by one; the
    // window must fail closed instead of panicking or wrapping.
    assert_unavailable_effects(
        i64::MAX,
        i64::MAX,
        &[("shahin_array_insert_at", vec![copy(0), int(0), int(9)])],
    );
}

// ---- 9. side paths and loops cannot justify counting a shift once ---------
#[test]
fn b3h_09_side_path_and_loop_shifts_stay_unavailable() {
    // Diamond: the shift is in one arm only, so it does not dominate the store.
    let mut mir = new_fn(6, 6);
    mir.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    mir.blocks[1].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), int(2)],
        place(2),
        2,
    );
    mir.blocks[2].terminator = Terminator::SwitchInt {
        discr: int(1),
        targets: vec![(0, 3)],
        otherwise: 4,
    };
    mir.blocks[3].terminator = call("shahin_array_remove_at", vec![copy(0), int(0)], place(5), 5);
    mir.blocks[4].terminator = goto(5);
    let mir = finish_store(mir, 5, 2);
    assert_unavailable(&mir);

    // Loop: the shift repeats, so "exactly once" is not proven.
    let mut looped = new_fn(6, 4);
    looped.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    looped.blocks[1].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), int(2)],
        place(2),
        2,
    );
    looped.blocks[2].terminator =
        call("shahin_array_remove_at", vec![copy(0), int(0)], place(5), 3);
    looped.blocks[3].instructions.push(Instruction::Assign(
        proj(2, &[f0()]),
        Rvalue::Use(tid(), int(1)),
    ));
    looped.blocks[3].terminator = goto(2);
    looped.projected_field_store_facts.push(fact(2, 3));
    assert_unavailable(&looped);

    // A live element borrow of the container also disables the proof.
    let mut borrowed = with_effects(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(0)])]);
    borrowed.borrows.push(BorrowData {
        place: place(0),
        kind: BorrowKind::Shared,
        region: 0,
        location: Location {
            block: 2,
            statement: 0,
        },
        fact: None,
        origin: BorrowOrigin::Source,
    });
    assert_unavailable(&borrowed);

    // Review R1: a shift that re-enters itself BEFORE the producer sits on a
    // cycle the producer->store window never sees. Counting it once would
    // shorten the proven length for an unknown number of removals.
    let mut reentrant = new_fn(6, 5);
    reentrant.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    reentrant.blocks[1].terminator =
        call("shahin_array_remove_at", vec![copy(0), int(0)], place(5), 2);
    reentrant.blocks[2].terminator = Terminator::SwitchInt {
        discr: copy(4),
        targets: vec![(1, 1)],
        otherwise: 3,
    };
    reentrant.blocks[3].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), int(2)],
        place(2),
        4,
    );
    let mut reentrant_fact = fact(2, 4);
    reentrant_fact.producer_block = 3;
    assert_unavailable(&store_at(reentrant, 4, reentrant_fact));
}

// ---- 10. honest counters, no vacate, neutral shadow -----------------------
#[test]
fn b3h_10_shifted_store_is_not_a_vacate_and_the_shadow_stays_neutral() {
    let mir = with_effects(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(0)])]);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "10: {}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "orphans"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Accept);

    let shadow = projected_store_shadow_report(std::slice::from_ref(&mir));
    assert!(
        shadow.contains("facts=1 validated=1 unavailable=0"),
        "10: shadow must validate the same window: {shadow}"
    );

    // B3G's tracked destruction still rejects inside a length-tracked window.
    let destroyed = with_effects(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(1), int(8), drop_cb()],
            ),
        ],
    );
    let report = evaluate(&destroyed);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "10b: {}", e.reason);
    assert!(diag_contains(
        &report,
        OGA_ELEMENT_HANDLE_INVALIDATED,
        "element-destroyed-before-store:3"
    ));
    assert_eq!(report.verdict, GateVerdict::Reject);
}
