// B3I (#68 full Form 3, `remove_drop` before the tracked index) -- gate controls.
//
// PREREGISTRATION_B3I (frozen sha 2b675692...) section 3: ten binding controls
// for the non-destructive `remove_drop` window on the single terminal authority
// (`OwnershipForward::evaluate`) with synthetic shipping MIR:
//   * `remove_drop(k)` with `k != kappa` frees a DIFFERENT box, so the handle
//     survives: below the tracked slot it shifts down one, above it stays put,
//     and the proven length shrinks by one (D36/D37), keeping the store
//     Satisfied instead of the old blanket Unavailable;
//   * `remove_drop` at the tracked index still destroys the handle's own box
//     (Reject, unchanged from B3F/B3G);
//   * a NULL/unknown destructor, a symbolic index, a side branch and a loop all
//     stay fail-closed, and counters/vacates/shadow stay honest and neutral.
//
// NOTE (declared evidence limit): source lowering emits neither the shifts nor
// `remove_drop`, so these gate-level synthetic-MIR witnesses are the binding
// evidence. No end-to-end source witness is claimed.

use std::collections::HashMap;

use shahin::mir::{
    Constant, Instruction, Location, MirFunction, Mutability, Operand, Place,
    ProjectedFieldStoreFact, Projection, Rvalue, Terminator,
};
use shahin::ownership_gate::{
    projected_store_shadow_report, CanonicalBorrowTable, CanonicalMoveTable, GateReport,
    GateVerdict, ObligationStatus, ObligationVerdict, OwnershipForward, OwnershipInput,
    OGA_ELEMENT_BORROW_CONFLICT, OGA_ELEMENT_EVIDENCE_GAP, OGA_ELEMENT_HANDLE_INVALIDATED,
    OGA_ELEMENT_OUT_OF_BOUNDS,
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

fn fact_operand(index: Operand, block: usize) -> ProjectedFieldStoreFact {
    ProjectedFieldStoreFact {
        producer_symbol: "shahin_array_element_box".into(),
        container: copy(0),
        container_is_addressable: true,
        index,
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

fn fact(index: i64, block: usize) -> ProjectedFieldStoreFact {
    fact_operand(int(index), block)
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
        "HB3I-10: {reason}"
    );
    assert!(checked <= candidates, "HB3I-10: {reason}");
    assert!(vacates <= validated, "HB3I-10: {reason}");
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

fn drop_args(index: i64) -> Vec<Operand> {
    vec![copy(0), int(index), int(8), drop_cb()]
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

fn assert_out_of_bounds(mir: &MirFunction) {
    let report = evaluate(mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "{}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0, "{}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 1, "{}", e.reason);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject, "{}", e.reason);
    assert!(
        diag_contains(&report, OGA_ELEMENT_OUT_OF_BOUNDS, "outside array length"),
        "{:?}",
        report.diagnostics
    );
}

fn assert_destroyed(mir: &MirFunction) {
    let report = evaluate(mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "{}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0, "{}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 1, "{}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0, "{}", e.reason);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject, "{}", e.reason);
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_HANDLE_INVALIDATED,
            "element-destroyed-before-store"
        ),
        "{:?}",
        report.diagnostics
    );
}

// ---- 1/2/3. a drop away from the tracked slot keeps the handle alive ---------
#[test]
fn b3i_01_drop_before_the_index_is_stable() {
    assert_stable(4, 2, &[("shahin_array_remove_drop", drop_args(0))]);
}

#[test]
fn b3i_02_two_drops_keep_the_tracked_index_in_bounds() {
    // L=4 -> 2, the box moves 2 -> 0: the stale fact index 2 would be OOB, the
    // tracked index 0 is not. No false Reject.
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_drop", drop_args(0)),
            ("shahin_array_remove_drop", drop_args(0)),
        ],
    );
}

#[test]
fn b3i_03_drop_after_the_index_is_stable() {
    // The dropped slot is above the handle's, so nothing moves; the length still
    // shrinks, which must be tracked for the bound check.
    assert_stable(4, 2, &[("shahin_array_remove_drop", drop_args(3))]);
    // Addendum A1: the drop runs BEFORE the producer, so the identity window
    // never sees it, yet it shortens the real array. Storing at index 2 of a
    // 3-slot array after one removal is out of bounds -- without the D37 count
    // the stale length 3 would wrongly accept it.
    assert_out_of_bounds(&store_with_effect_before_producer(
        3,
        2,
        "shahin_array_remove_drop",
        drop_args(0),
    ));
}

// ---- 4. dropping the tracked slot itself is still a proven destruction ------
#[test]
fn b3i_04_drop_at_the_tracked_index_stays_rejected() {
    assert_destroyed(&with_effects(
        4,
        2,
        &[("shahin_array_remove_drop", drop_args(2))],
    ));
    // The tracked index, not the stale fact index, decides: insert_at(0) moves
    // the box to slot 3, so remove_drop(3) destroys exactly that box.
    assert_destroyed(&with_effects(
        4,
        2,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            ("shahin_array_remove_drop", drop_args(3)),
        ],
    ));
}

// ---- 5. remove_drop and remove_at share one removal counter ----------------
#[test]
fn b3i_05_drop_and_remove_compose() {
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_drop", drop_args(0)),
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
        ],
    );
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            ("shahin_array_remove_drop", drop_args(0)),
        ],
    );
}

// ---- 6. an unproven destructor or element size stays fail-closed -----------
#[test]
fn b3i_06_unknown_destructor_or_size_stays_unavailable() {
    // NULL-like callback: nothing proves the removed box was the only casualty.
    assert_unavailable_effects(
        4,
        2,
        &[(
            "shahin_array_remove_drop",
            vec![copy(0), int(0), int(8), int(0)],
        )],
    );
    // A non-constant callback is unknown code.
    assert_unavailable_effects(
        4,
        2,
        &[(
            "shahin_array_remove_drop",
            vec![copy(0), int(0), int(8), copy(4)],
        )],
    );
    // A negative/unknown element size is outside the canonical runtime shape.
    assert_unavailable_effects(
        4,
        2,
        &[(
            "shahin_array_remove_drop",
            vec![copy(0), int(0), int(-1), drop_cb()],
        )],
    );
}

// ---- 7. symbolic indices never move ---------------------------------------
#[test]
fn b3i_07_symbolic_index_is_only_provable_when_equal() {
    // fact.index and the drop index are the same simple local: the descriptor
    // removed is exactly the handle's own.
    let mir = with_effects(4, 2, &[]);
    let mut symbolic = new_fn(6, 4);
    symbolic.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    symbolic.blocks[1].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), copy(3)],
        place(2),
        2,
    );
    symbolic.blocks[2].terminator = call(
        "shahin_array_remove_drop",
        vec![copy(0), copy(3), int(8), drop_cb()],
        place(5),
        3,
    );
    let record = fact_operand(copy(3), 3);
    assert_destroyed(&store_at(symbolic, 3, record));
    drop(mir);

    // A different symbolic index cannot be ordered against the tracked one.
    let mut different = new_fn(6, 4);
    different.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    different.blocks[1].terminator = call(
        "shahin_array_element_box",
        vec![copy(0), copy(3)],
        place(2),
        2,
    );
    different.blocks[2].terminator = call(
        "shahin_array_remove_drop",
        vec![copy(0), copy(4), int(8), drop_cb()],
        place(5),
        3,
    );
    let record = fact_operand(copy(3), 3);
    assert_unavailable(&store_at(different, 3, record));
}

// ---- 8. a drop on a side branch cannot shorten the proven length -----------
#[test]
fn b3i_08_side_path_drop_stays_unavailable() {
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
    mir.blocks[3].terminator = call("shahin_array_remove_drop", drop_args(0), place(5), 5);
    mir.blocks[4].terminator = goto(5);
    let mir = finish_store(mir, 5, 2);
    assert_unavailable(&mir);
}

// ---- 9. a re-entrant drop before the producer cannot be counted once -------
#[test]
fn b3i_09_reentrant_drop_stays_unavailable() {
    let mut reentrant = new_fn(6, 5);
    reentrant.blocks[0].terminator = call("shahin_array_new", vec![int(4)], place(0), 1);
    reentrant.blocks[1].terminator = call("shahin_array_remove_drop", drop_args(0), place(5), 2);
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
    let mut record = fact(2, 4);
    record.producer_block = 3;
    assert_unavailable(&store_at(reentrant, 4, record));
}

// ---- 10. honest counters, no vacate, neutral shadow ------------------------
#[test]
fn b3i_10_drop_shift_is_not_a_vacate_and_the_shadow_stays_neutral() {
    let mir = with_effects(4, 2, &[("shahin_array_remove_drop", drop_args(0))]);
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

    // The destructive drop keeps its counter shape: one violation, no vacate.
    let destroyed = with_effects(4, 2, &[("shahin_array_remove_drop", drop_args(2))]);
    let destroyed_report = evaluate(&destroyed);
    let d = elem(&destroyed_report);
    assert_eq!(d.status, ObligationStatus::Failed, "10: {}", d.reason);
    assert_eq!(f2(&d.reason, "checked"), 1);
    assert_eq!(f2(&d.reason, "violations"), 1);
    assert_eq!(f2(&d.reason, "vacates"), 0);
}
