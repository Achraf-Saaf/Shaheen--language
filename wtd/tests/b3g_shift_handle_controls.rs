// B3G (#68 full Form 3, shifts) -- handle index-across-shift GATE controls.
//
// PREREGISTRATION_B3G (frozen sha cd13a7e1...) section 3: ten binding controls
// on the single terminal authority (`OwnershipForward::evaluate`) with
// synthetic shipping MIR, for the two declared directions of the shift slice:
//   * `insert_at`/`remove_at` move slot descriptors without freeing any box, so
//     the handle's box stays valid and its tracked index moves by one
//     (D24/D25) => Accept;
//   * `remove_drop` at the TRACKED index frees the handle's own box => proven
//     use-after-free (D26) => Reject, including after a preceding shift, which
//     B3F cannot see because its fact index is stale;
//   * `remove_at` at the tracked index discards the descriptor without
//     destroying it (orphaned) and any non-constant shift index stays
//     fail-closed `Unavailable` (D28);
//   * counters stay honest and the shadow stays non-authoritative.
//
// NOTE (declared evidence limit): source lowering emits neither the shifts nor
// `remove_drop`, so these gate-level synthetic-MIR witnesses are the binding
// evidence. No end-to-end source witness is claimed.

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
fn element_box(container: Operand, index: Operand, handle: usize, target: usize) -> Terminator {
    call(
        "shahin_array_element_box",
        vec![container, index],
        place(handle),
        target,
    )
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

fn fact(
    path: Vec<Projection>,
    index: i64,
    block: usize,
    statement: usize,
) -> ProjectedFieldStoreFact {
    ProjectedFieldStoreFact {
        producer_symbol: "shahin_array_element_box".into(),
        container: copy(0),
        container_is_addressable: true,
        index: int(index),
        handle_local: 2,
        producer_block: 1,
        location: Location { block, statement },
        field_path: path,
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
        "HB3G-10: {reason}"
    );
    assert!(checked <= candidates, "HB3G-10: {reason}");
    assert!(vacates <= validated, "HB3G-10: {reason}");
}

fn diag_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

// array_new(len) -> element_box(local0, fact_index) -> handle2
// -> one call per effect, chained -> store through handle2 -> return.
fn with_effects(length: i64, fact_index: i64, effects: &[(&str, Vec<Operand>)]) -> MirFunction {
    let n = effects.len();
    let mut mir = new_fn(6, 3 + n);
    mir.blocks[0].terminator = call("shahin_array_new", vec![int(length)], place(0), 1);
    mir.blocks[1].terminator = element_box(copy(0), int(fact_index), 2, 2);
    for (offset, (symbol, args)) in effects.iter().enumerate() {
        let block = 2 + offset;
        mir.blocks[block].terminator = call(symbol, args.clone(), place(5), block + 1);
    }
    let store_block = 2 + n;
    mir.blocks[store_block]
        .instructions
        .push(Instruction::Assign(
            proj(2, &[f0()]),
            Rvalue::Use(tid(), int(1)),
        ));
    mir.blocks[store_block].terminator = ret();
    mir.projected_field_store_facts
        .push(fact(vec![f0()], fact_index, store_block, 0));
    mir
}

fn assert_stable(length: i64, fact_index: i64, effects: &[(&str, Vec<Operand>)]) {
    let report = evaluate(&with_effects(length, fact_index, effects));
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
        "{effects:?}: a proven-stable window must raise no gap: {:?}",
        report.diagnostics
    );
}

fn assert_unavailable(length: i64, fact_index: i64, effects: &[(&str, Vec<Operand>)]) {
    let report = evaluate(&with_effects(length, fact_index, effects));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "{effects:?}: {}",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 0, "{effects:?}");
    assert_eq!(f2(&e.reason, "violations"), 0, "{effects:?}");
    // Fail-closed for one of the two declared reasons: the window mutation is
    // not modelled (a non-canonical/unprovable shift) or the array length is no
    // longer proven after a left shift (D24').
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_EVIDENCE_GAP,
            "container-mutated-in-window"
        ) || diag_contains(
            &report,
            OGA_ELEMENT_EVIDENCE_GAP,
            "array length is not proven at the projected store"
        ),
        "{effects:?}: must stay fail-closed: {}",
        e.reason
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept, "{effects:?}");
}

fn assert_invalidated(
    length: i64,
    fact_index: i64,
    effects: &[(&str, Vec<Operand>)],
    block: usize,
) {
    let mir = with_effects(length, fact_index, effects);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Failed,
        "{effects:?}: {}",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 0, "{effects:?}");
    assert_eq!(f2(&e.reason, "unavailable"), 0, "{effects:?}");
    assert_eq!(f2(&e.reason, "violations"), 1, "{effects:?}");
    assert_eq!(f2(&e.reason, "vacates"), 0, "{effects:?}");
    let reason = format!("element-destroyed-before-store:{block}");
    assert!(
        diag_contains(&report, OGA_ELEMENT_HANDLE_INVALIDATED, &reason),
        "{effects:?}: must name the destruction: {:?}",
        report.diagnostics
    );
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject, "{effects:?}");
}

// ---- 1/2/3. insert_at shifts the box right; the handle stays valid --------
#[test]
fn b3g_01_insert_before_the_index_is_stable() {
    assert_stable(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), int(0), int(9)])],
    );
}

#[test]
fn b3g_02_insert_at_the_index_is_stable() {
    assert_stable(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), int(2), int(9)])],
    );
}

#[test]
fn b3g_03_insert_after_the_index_is_stable() {
    assert_stable(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), int(3), int(9)])],
    );
}

// ---- 4/5. remove_at shifts left; removing the tracked slot is orphaned ----
#[test]
fn b3g_04_remove_before_the_index_is_stable() {
    // B3H (declared before the edit): the definitely-executed left shift now
    // shortens the proven length and the bound follows the tracked index.
    assert_stable(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(0)])]);
}

#[test]
fn b3g_05_remove_at_the_tracked_index_is_orphaned_not_proven() {
    // The descriptor is discarded without a destructor: the array no longer
    // holds the box, so no claim is made either way.
    assert_unavailable(4, 2, &[("shahin_array_remove_at", vec![copy(0), int(2)])]);
}

// ---- 6. the shifted destroy is now visible (new B3G capability) -----------
#[test]
fn b3g_06_insert_then_remove_drop_at_the_shifted_index_is_rejected() {
    // fact index 0 -> insert_at(0) moves the box to slot 1 -> remove_drop(1)
    // frees exactly that box. B3F compares against the stale fact index 0 and
    // would miss it.
    assert_invalidated(
        4,
        0,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(1), int(8), drop_cb()],
            ),
        ],
        3,
    );
}

// ---- 7. after a left shift the tracked index shrinks ----------------------
#[test]
fn b3g_07_remove_then_destroy_at_the_tracked_index_is_rejected() {
    assert_invalidated(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(1), int(8), drop_cb()],
            ),
        ],
        3,
    );
    // B3I (pin addendum): destroying the OTHER box leaves our box alive; the
    // left shift moves it to slot 0 and the proven length becomes 2, so the
    // window is stable instead of the old blanket Unavailable.
    assert_stable(
        4,
        2,
        &[
            ("shahin_array_remove_at", vec![copy(0), int(0)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(0), int(8), drop_cb()],
            ),
        ],
    );
}

// ---- 8. unprovable shifts stay unavailable --------------------------------
#[test]
fn b3g_08_nonconstant_or_null_destructor_stays_unavailable() {
    // The tracked destroy needs a function-constant destructor.
    assert_unavailable(
        4,
        0,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(1), int(8), int(0)],
            ),
        ],
    );
    // A non-constant shift index cannot be ordered against the tracked index.
    assert_unavailable(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), copy(3), int(9)])],
    );
    // A negative shift index is not the canonical runtime shape.
    assert_unavailable(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), int(-1), int(9)])],
    );
    // A shift on a different place is never assumed to be the same container.
    assert_unavailable(4, 2, &[("shahin_array_remove_at", vec![copy(1), int(0)])]);
}

// ---- 9. non-monotone permutations and element borrows stay fail-closed ----
#[test]
fn b3g_09_permutations_and_element_borrows_stay_unavailable() {
    for symbol in [
        "shahin_array_reverse",
        "shahin_array_rotate_left",
        "shahin_array_sort",
    ] {
        assert_unavailable(4, 2, &[(symbol, vec![copy(0)])]);
    }
    // A live element borrow of the container is dangled by any reallocation the
    // shift may trigger, so even a canonical insert is not a witness.
    let mut mir = with_effects(
        4,
        2,
        &[("shahin_array_insert_at", vec![copy(0), int(0), int(9)])],
    );
    mir.borrows.push(BorrowData {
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
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "borrowed: {}",
        e.reason
    );
    assert_ne!(report.verdict, GateVerdict::Accept, "borrowed");
}

// ---- 10. honest counters, no vacate, non-authoritative shadow -------------
#[test]
fn b3g_10_shifted_invalidation_is_not_a_vacate_and_the_shadow_stays_neutral() {
    let mir = with_effects(
        4,
        0,
        &[
            ("shahin_array_insert_at", vec![copy(0), int(0), int(9)]),
            (
                "shahin_array_remove_drop",
                vec![copy(0), int(1), int(8), drop_cb()],
            ),
        ],
    );
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "10: {}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "orphans"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);

    let shadow = projected_store_shadow_report(std::slice::from_ref(&mir));
    assert!(
        shadow.contains("facts=1 validated=0 unavailable=1"),
        "10: shadow must stay neutral: {shadow}"
    );
    assert!(
        shadow.contains("reason=element-destroyed-before-store:3"),
        "10: shadow must name the shifted destruction: {shadow}"
    );
}
