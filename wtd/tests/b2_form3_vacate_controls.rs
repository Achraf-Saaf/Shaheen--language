// B2 (#68) -- Option B Form-3 vacate-on-write GATE-LEVEL controls.
//
// PREREGISTRATION_B2 section 6: eleven binding negative/positive controls that
// isolate the one legal exemption introduced by B2 (frozen decision D5) on the
// SINGLE terminal authority (`OwnershipForward::evaluate`), using synthetic
// shipping MIR. They prove:
//   * exactly ONE `Drop(handle[field_path])` immediately before the store is
//     exempted, because the very next Assign re-initialises the same cell;
//   * any other drop (different field, handle root, container root, doubled,
//     non-adjacent, other block) stays fail-closed `drop-in-window`;
//   * the nested `[Field,Field]` path is accepted ONLY with a literal, ordered
//     match to the store, and three components stay outside the slice;
//   * `form2_vacates` is honest: it only counts a VALIDATED fact, so
//     `vacates <= validated` and an out-of-bounds store counts 0.
//
// Every control also checks the honest counter identity:
//   form2_checked == validated + unavailable + violations, checked <= candidates,
//   vacates <= validated.

use std::collections::HashMap;

use shahin::mir::{
    Constant, Instruction, Location, MirFunction, Mutability, Operand, Place,
    ProjectedFieldStoreFact, Projection, Rvalue, Terminator, DROP_ID_UNASSIGNED,
};
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateReport, GateVerdict, ObligationStatus,
    ObligationVerdict, OwnershipForward, OwnershipInput, OGA_ELEMENT_BORROW_CONFLICT,
    OGA_ELEMENT_EVIDENCE_GAP, OGA_ELEMENT_OUT_OF_BOUNDS,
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

fn drop_of(place: Place) -> Instruction {
    Instruction::Drop(place, DROP_ID_UNASSIGNED)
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
        "HB2-7: checked must equal validated+unavailable+violations ({reason})"
    );
    assert!(
        checked <= candidates,
        "HB2-7: checked <= candidates ({reason})"
    );
    assert!(
        vacates <= validated,
        "HB2-7: vacates <= validated ({reason})"
    );
}

fn diag_contains(report: &GateReport, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP && d.message.contains(needle))
}

// Shared skeleton: array_new(len 2) -> element_box(container, index) -> store.
// The store lives in block 2 at the caller-chosen statement index.
fn skeleton(index: i64) -> MirFunction {
    let mut mir = new_fn(6, 3);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(index), 2, 2);
    mir
}

// ---- 1. legal vacate on a one-field path -----------------------------------
fn legal_vacate_one_field() -> MirFunction {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    mir
}

#[test]
fn b2_01_legal_vacate_of_the_store_destination_is_satisfied() {
    let report = evaluate(&legal_vacate_one_field());
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "1: {}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 1);
    assert_counters_honest(&e.reason);
    // The synthetic Drop carries no drop-schedule record, so the DROP
    // obligation (a different authority) is Unavailable in this hand-built
    // fixture. Element safety must nevertheless be gap-free here; terminal
    // Accept/Reject for the real programs is measured on the CLI
    // (measure_b2 rows: four Accept, OOB Reject).
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP),
        "1: element safety must raise no gap: {}",
        e.reason
    );
}

// ---- 2. legal vacate on a two-field (nested) path --------------------------
fn legal_vacate_nested() -> MirFunction {
    let path = vec![f0(), f1()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    mir
}

#[test]
fn b2_02_legal_vacate_on_a_nested_two_field_path_is_satisfied() {
    let report = evaluate(&legal_vacate_nested());
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "2: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "vacates"), 1);
    assert_counters_honest(&e.reason);
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP),
        "2: element safety must raise no gap: {}",
        e.reason
    );
}

// ---- 3. drop of a DIFFERENT field is not a vacate --------------------------
#[test]
fn b2_03_drop_of_a_different_field_is_unavailable() {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &[f1()])));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "3: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(
        diag_contains(&report, "drop-in-window"),
        "3 must name the window drop: {}",
        e.reason
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 4. drop of the handle root is not a vacate ----------------------------
#[test]
fn b2_04_drop_of_the_handle_root_is_unavailable() {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(place(2)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "4: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(diag_contains(&report, "drop-in-window"), "4: {}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 5. drop of the container root is not a vacate -------------------------
#[test]
fn b2_05_drop_of_the_container_root_is_unavailable() {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(place(0)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "5: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(diag_contains(&report, "drop-in-window"), "5: {}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 6. a second vacate of the same destination is excess ------------------
// Only the ADJACENT drop is exempted; the extra one is still an unmodeled
// drop in the window (D5: exactly one).
#[test]
fn b2_06_double_vacate_is_unavailable() {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 2));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "6: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(diag_contains(&report, "drop-in-window"), "6: {}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 7. a matching drop that is not adjacent is not a vacate --------------
#[test]
fn b2_07_non_adjacent_vacate_is_unavailable() {
    let path = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2]
        .instructions
        .push(Instruction::Assign(place(5), Rvalue::Use(tid(), int(3))));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 2));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "7: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(diag_contains(&report, "drop-in-window"), "7: {}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 8. a matching drop in a DIFFERENT block is not a vacate --------------
#[test]
fn b2_08_vacate_in_a_different_block_is_unavailable() {
    let path = vec![f0()];
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].terminator = goto(3);
    mir.blocks[3].instructions.push(write(&path, 1));
    mir.blocks[3].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 3, 0));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "8: {}", e.reason);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(diag_contains(&report, "drop-in-window"), "8: {}", e.reason);
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 9. a forged fact path that matches no store is not resolved ----------
#[test]
fn b2_09_forged_nested_path_is_store_not_found() {
    let stored = vec![f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &stored)));
    mir.blocks[2].instructions.push(write(&stored, 1));
    mir.blocks[2].terminator = ret();
    // The record claims two components; the shipping store writes one.
    mir.projected_field_store_facts
        .push(fact(vec![f0(), f1()], 0, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "9: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert!(
        diag_contains(&report, "store-not-found"),
        "9 must refuse to match an approximated path: {}",
        e.reason
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 10. a three-component path stays outside the slice -------------------
#[test]
fn b2_10_three_component_path_is_outside_slice() {
    let path = vec![f0(), f1(), f0()];
    let mut mir = skeleton(0);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 0, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "10: {}", e.reason);
    assert!(
        diag_contains(&report, "field-path-outside-slice"),
        "10 must cap depth: {}",
        e.reason
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 11. nested vacate with a constant out-of-range index -----------------
// The vacate is legal but the bounds question is reached and FAILS: the fact
// is a violation, so it must never be counted as a validated vacate.
#[test]
fn b2_11_nested_vacate_out_of_bounds_is_failed_without_vacates() {
    let path = vec![f0(), f1()];
    let mut mir = skeleton(5);
    mir.blocks[2].instructions.push(drop_of(proj(2, &path)));
    mir.blocks[2].instructions.push(write(&path, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(path, 5, 2, 1));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "11: {}", e.reason);
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert!(report
        .diagnostics
        .iter()
        .any(|d| d.code == OGA_ELEMENT_OUT_OF_BOUNDS));
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);
}
