// B3 (#68) -- Option B Form-3 RELATIONAL effect GATE-LEVEL controls.
//
// PREREGISTRATION_B3 section 6: ten binding controls that isolate the one
// legal change introduced by B3 (frozen decisions D9-D13) on the SINGLE
// terminal authority (`OwnershipForward::evaluate`), using synthetic shipping
// MIR in the B1/B2 style. They prove:
//   * a `shahin_array_free` of the EXACT container place inside the
//     producer->store effect window is a PROVEN use-after-free => Reject;
//   * a free of a different/copied place is NOT assumed to alias => the
//     existing fail-closed `container-mutated-in-window` path stays;
//   * every other structural mutation (push/grow/insert/remove/reverse/
//     rotate/sort/replace/take/remove_drop/copy_in/set_owned) stays
//     fail-closed `Unavailable` (D12: no capability widening);
//   * the nested `[Field,Field]` path (B2 integration) reaches the same
//     Reject when the container is provably freed;
//   * counters stay honest (`checked == validated + unavailable + violations`,
//     `checked <= candidates`, `vacates <= validated`) and the shadow stays
//     non-authoritative: a Violation is recorded there as `unavailable`.
//
// NOTE (declared evidence limit, PREREGISTRATION_B3 section 1): the public
// `شاهين_array_free` call is still fail-closed before artifact (B17), so these
// gate-level synthetic-MIR witnesses are the binding evidence. No end-to-end
// source witness is claimed.

use std::collections::HashMap;

use shahin::mir::{
    Constant, Instruction, Location, MirFunction, Mutability, Operand, Place,
    ProjectedFieldStoreFact, Projection, Rvalue, Terminator,
};
use shahin::ownership_gate::{
    projected_store_shadow_report, CanonicalBorrowTable, CanonicalMoveTable, GateReport,
    GateVerdict, ObligationStatus, ObligationVerdict, OwnershipForward, OwnershipInput,
    OGA_ELEMENT_BORROW_CONFLICT, OGA_ELEMENT_EVIDENCE_GAP, OGA_ELEMENT_USE_AFTER_FREE,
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
fn f0() -> Projection {
    Projection::Field(0)
}
fn f1() -> Projection {
    Projection::Field(1)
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
fn array_new(container: usize, length: i64, target: usize) -> Terminator {
    call(
        "shahin_array_new",
        vec![int(length)],
        place(container),
        target,
    )
}
fn element_box(container: Operand, index: Operand, handle: usize, target: usize) -> Terminator {
    call(
        "shahin_array_element_box",
        vec![container, index],
        place(handle),
        target,
    )
}
fn ret() -> Terminator {
    Terminator::Return { value: None }
}
fn goto(target: usize) -> Terminator {
    Terminator::Goto(target)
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

fn write(path: &[Projection], value: i64) -> Instruction {
    Instruction::Assign(proj(2, path), Rvalue::Use(tid(), int(value)))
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
        "HB3-6: checked must equal validated+unavailable+violations ({reason})"
    );
    assert!(
        checked <= candidates,
        "HB3-6: checked <= candidates ({reason})"
    );
    assert!(
        vacates <= validated,
        "HB3-6: vacates <= validated ({reason})"
    );
}

fn diag_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

// Skeleton: array_new(len 2, local0) -> element_box(local0, 0) -> handle2
// -> effect block 2 -> store in block 3. The effect block is exactly the
// producer->store window (target 2 .. site 3).
fn effect_skeleton() -> MirFunction {
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].terminator = goto(3);
    mir
}

// Append the Form-2 field store to block 3 and its honest identity record.
fn with_store(path: &[Projection], mut mir: MirFunction) -> MirFunction {
    mir.blocks[3].instructions.push(write(path, 1));
    mir.blocks[3].terminator = ret();
    mir.projected_field_store_facts
        .push(fact(path.to_vec(), 0, 3, 0));
    mir
}

// Interpose a call in the effect window. `arg0` is the sole free operand; the
// destination local 5 is never part of the identity (handle 2 / container 0).
fn with_effect(symbol: &str, arg0: Operand) -> MirFunction {
    let mut mir = effect_skeleton();
    mir.blocks[2].terminator = call(symbol, vec![arg0], place(5), 3);
    with_store(&[f0()], mir)
}

// ---- 1. positive reference: no interposed effect ---------------------------
#[test]
fn b3_01_valid_form2_without_effect_is_satisfied() {
    let mir = with_store(&[f0()], effect_skeleton());
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "1: {}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert_counters_honest(&e.reason);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP),
        "1: no effect must raise no gap: {}",
        e.reason
    );
}

// ---- 2. free of the EXACT container place is a proven use-after-free -------
#[test]
fn b3_02_exact_place_container_free_in_window_is_rejected() {
    let mir = with_effect("shahin_array_free", copy(0));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "2: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_USE_AFTER_FREE,
            "container-freed-before-store:2"
        ),
        "2: the proven free must name its window block: {:?}",
        report.diagnostics
    );
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);
}

// ---- 3. free of a DIFFERENT place is not assumed to alias ------------------
#[test]
fn b3_03_free_of_a_copied_place_stays_unavailable() {
    let report = evaluate(&with_effect("shahin_array_free", copy(1)));
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "3: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_EVIDENCE_GAP,
            "container-mutated-in-window"
        ),
        "3: a non-aliasing free must stay fail-closed: {}",
        e.reason
    );
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_USE_AFTER_FREE),
        "3: no proven free => no use-after-free diagnostic"
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 4/5. same-container growth mutators stay fail-closed ------------------
#[test]
fn b3_04_push_on_the_same_container_stays_unavailable() {
    let report = evaluate(&with_effect("shahin_array_push", copy(0)));
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "4: {}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert!(diag_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "container-mutated-in-window"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b3_05_grow_on_the_same_container_stays_unavailable() {
    let report = evaluate(&with_effect("shahin_array_grow", copy(0)));
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "5: {}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert!(diag_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "container-mutated-in-window"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 6. insert/remove stay fail-closed -------------------------------------
#[test]
fn b3_06_insert_and_remove_stay_unavailable() {
    for symbol in ["shahin_array_insert_at", "shahin_array_remove_at"] {
        let report = evaluate(&with_effect(symbol, copy(0)));
        let e = elem(&report);
        assert_eq!(
            e.status,
            ObligationStatus::Unavailable,
            "6 {symbol}: {}",
            e.reason
        );
        assert_eq!(f2(&e.reason, "violations"), 0, "6 {symbol}");
        assert!(
            diag_contains(
                &report,
                OGA_ELEMENT_EVIDENCE_GAP,
                "container-mutated-in-window"
            ),
            "6 {symbol}: {}",
            e.reason
        );
        assert_counters_honest(&e.reason);
        assert_ne!(report.verdict, GateVerdict::Accept);
    }
}

// ---- 7. reorder/sort stay fail-closed --------------------------------------
#[test]
fn b3_07_reorder_and_sort_stay_unavailable() {
    for symbol in [
        "shahin_array_reverse",
        "shahin_array_rotate_left",
        "shahin_array_sort",
    ] {
        let report = evaluate(&with_effect(symbol, copy(0)));
        let e = elem(&report);
        assert_eq!(
            e.status,
            ObligationStatus::Unavailable,
            "7 {symbol}: {}",
            e.reason
        );
        assert_eq!(f2(&e.reason, "violations"), 0, "7 {symbol}");
        assert!(
            diag_contains(
                &report,
                OGA_ELEMENT_EVIDENCE_GAP,
                "container-mutated-in-window"
            ),
            "7 {symbol}: {}",
            e.reason
        );
        assert_counters_honest(&e.reason);
        assert_ne!(report.verdict, GateVerdict::Accept);
    }
}

// ---- 8. replace/take/drop/copy-in/set-owned stay fail-closed --------------
#[test]
fn b3_08_replace_take_copy_and_set_owned_stay_unavailable() {
    for symbol in [
        "shahin_array_replace_move",
        "shahin_array_take",
        "shahin_array_remove_drop",
        "shahin_array_copy_in",
        "shahin_array_set_owned",
    ] {
        let report = evaluate(&with_effect(symbol, copy(0)));
        let e = elem(&report);
        assert_eq!(
            e.status,
            ObligationStatus::Unavailable,
            "8 {symbol}: {}",
            e.reason
        );
        assert_eq!(f2(&e.reason, "violations"), 0, "8 {symbol}");
        assert!(
            diag_contains(
                &report,
                OGA_ELEMENT_EVIDENCE_GAP,
                "container-mutated-in-window"
            ),
            "8 {symbol}: {}",
            e.reason
        );
        assert_counters_honest(&e.reason);
        assert_ne!(report.verdict, GateVerdict::Accept);
    }
}

// ---- 9. B2 nested [Field,Field] path still reaches the proven Reject ------
#[test]
fn b3_09_nested_two_field_path_free_is_rejected() {
    let path = vec![f0(), f1()];
    let mut mir = effect_skeleton();
    mir.blocks[2].terminator = call("shahin_array_free", vec![copy(0)], place(5), 3);
    let mir = with_store(&path, mir);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "9: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_USE_AFTER_FREE,
            "container-freed-before-store:2"
        ),
        "9: nested path must reach the same proven free: {:?}",
        report.diagnostics
    );
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);
}

// ---- 10. honest counters + non-authoritative shadow -----------------------
#[test]
fn b3_10_violation_is_not_a_vacate_and_the_shadow_stays_neutral() {
    let mir = with_effect("shahin_array_free", copy(0));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "10: {}", e.reason);
    // A Violation is counter-evidence, never a validated store or a vacate.
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "orphans"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);

    // HB3-7 / D12: the shadow reporter has no verdict authority. It must
    // record the same fact as neutral `unavailable`, not as validated and not
    // as a Reject of its own.
    let shadow = projected_store_shadow_report(std::slice::from_ref(&mir));
    assert!(
        shadow.contains("facts=1 validated=0 unavailable=1"),
        "10: shadow must stay neutral: {shadow}"
    );
    assert!(
        shadow.contains("reason=container-freed-before-store:2"),
        "10: shadow must name the proven free: {shadow}"
    );
}
