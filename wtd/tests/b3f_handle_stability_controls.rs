// B3F (#68 full Form 3) -- handle stability/invalidation GATE-LEVEL controls.
//
// PREREGISTRATION_B3F section 6: ten binding controls for the two declared
// directions of the full Form-3 slice (frozen decisions D19-D23), on the
// SINGLE terminal authority (`OwnershipForward::evaluate`) with synthetic
// shipping MIR in the B1/B2/B3 style:
//   * `shahin_array_element_box` returns the box stored in the slot -- a
//     separate allocation -- so growing/relocating the slot buffer
//     (`push`/`push_move`/`grow`, canonical arity, exact same container
//     place) does NOT invalidate the handle => Accept;
//   * `remove_drop` on the exact container at the handle's own (proven) index
//     with a function-constant destructor frees that box => proven
//     use-after-free => Reject; `replace_move` is NOT assumed to destroy (its
//     runtime no-ops when src == destination), so it stays Unavailable;
//   * every other mutation, a different place, a non-canonical arity and an
//     unprovable index stay fail-closed `Unavailable` (no assumption, no
//     optimistic aliasing);
//   * counters stay honest (`checked == validated + unavailable + violations`,
//     `checked <= candidates`, `vacates <= validated`) and the shadow stays
//     non-authoritative (a Violation is recorded there as `unavailable`).
//
// NOTE (declared evidence limit, PREREGISTRATION_B3F section 7): source
// lowering emits the producer and the store with no source-level slot for an
// intervening growth call, and the public free is still gated by B17, so these
// gate-level synthetic-MIR witnesses are the binding evidence. No end-to-end
// source witness is claimed for this slice.

use std::collections::HashMap;

use shahin::mir::{
    Constant, Instruction, Location, MirFunction, Mutability, Operand, Place,
    ProjectedFieldStoreFact, Projection, Rvalue, Terminator,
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
/// A function reference (the only MIR representation of a drop callback).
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
        "HB3F-7: checked must equal validated+unavailable+violations ({reason})"
    );
    assert!(
        checked <= candidates,
        "HB3F-7: checked <= candidates ({reason})"
    );
    assert!(
        vacates <= validated,
        "HB3F-7: vacates <= validated ({reason})"
    );
}

fn diag_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

// Skeleton: array_new(len, local0) -> element_box(local0, 0) -> handle2
// -> effect block 2 -> store in block 3.
fn skeleton(length: i64) -> MirFunction {
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, length, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].terminator = goto(3);
    mir
}

fn with_store(path: &[Projection], mut mir: MirFunction) -> MirFunction {
    mir.blocks[3].instructions.push(write(path, 1));
    mir.blocks[3].terminator = ret();
    mir.projected_field_store_facts
        .push(fact(path.to_vec(), 0, 3, 0));
    mir
}

// Interpose one call in the effect window. Its destination local 5 is never
// part of the identity (handle 2 / container 0 / index 0).
fn with_effect(length: i64, symbol: &str, args: Vec<Operand>) -> MirFunction {
    let mut mir = skeleton(length);
    mir.blocks[2].terminator = call(symbol, args, place(5), 3);
    with_store(&[f0()], mir)
}

fn assert_stable(symbol: &str, length: i64, args: Vec<Operand>) {
    let report = evaluate(&with_effect(length, symbol, args));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Satisfied,
        "{symbol}: {}",
        e.reason
    );
    assert_eq!(f2(&e.reason, "candidates"), 1, "{symbol}");
    assert_eq!(f2(&e.reason, "checked"), 1, "{symbol}");
    assert_eq!(f2(&e.reason, "validated"), 1, "{symbol}");
    assert_eq!(f2(&e.reason, "unavailable"), 0, "{symbol}");
    assert_eq!(f2(&e.reason, "violations"), 0, "{symbol}");
    assert_eq!(f2(&e.reason, "vacates"), 0, "{symbol}");
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Accept, "{symbol}");
    assert!(
        !report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP),
        "{symbol}: a proven-stable growth must raise no gap: {:?}",
        report.diagnostics
    );
}

fn assert_unavailable(symbol: &str, args: Vec<Operand>) {
    let report = evaluate(&with_effect(2, symbol, args));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "{symbol}: {}",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 0, "{symbol}");
    assert_eq!(f2(&e.reason, "violations"), 0, "{symbol}");
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_EVIDENCE_GAP,
            "container-mutated-in-window"
        ),
        "{symbol}: must stay fail-closed: {}",
        e.reason
    );
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept, "{symbol}");
}

fn assert_invalidated(symbol: &str, args: Vec<Operand>) {
    let report = evaluate(&with_effect(2, symbol, args));
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Failed, "{symbol}: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0, "{symbol}");
    assert_eq!(f2(&e.reason, "unavailable"), 0, "{symbol}");
    assert_eq!(f2(&e.reason, "violations"), 1, "{symbol}");
    assert_eq!(f2(&e.reason, "vacates"), 0, "{symbol}");
    assert!(
        diag_contains(
            &report,
            OGA_ELEMENT_HANDLE_INVALIDATED,
            "element-destroyed-before-store:2"
        ),
        "{symbol}: the proven element destruction must be named: {:?}",
        report.diagnostics
    );
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject, "{symbol}");
}

// ---- 1/2/3. canonical growth on the same container keeps the handle valid ---
#[test]
fn b3f_01_push_on_same_container_is_stable() {
    assert_stable("shahin_array_push", 2, vec![copy(0), int(7)]);
}

#[test]
fn b3f_02_push_move_on_same_container_is_stable() {
    assert_stable("shahin_array_push_move", 2, vec![copy(0), copy(3), int(8)]);
}

#[test]
fn b3f_03_grow_on_same_container_is_stable() {
    assert_stable("shahin_array_grow", 2, vec![copy(0), int(3)]);
}

// ---- 4/5. relocation pressure: the slot buffer necessarily moves, the box does not
#[test]
fn b3f_04_push_on_a_full_allocation_is_stable() {
    // length == capacity (4): the runtime push must realloc the slot buffer.
    assert_stable("shahin_array_push", 4, vec![copy(0), int(7)]);
}

#[test]
fn b3f_05_grow_past_capacity_is_stable() {
    // grow(64) on a length-2 array: reserve mallocs a new buffer and frees the old.
    assert_stable("shahin_array_grow", 2, vec![copy(0), int(64)]);
}

// ---- 6. a different receiver place is never assumed non-aliasing ------------
#[test]
fn b3f_06_growth_on_a_different_place_stays_unavailable() {
    assert_unavailable("shahin_array_push", vec![copy(1), int(7)]);
    assert_unavailable("shahin_array_grow", vec![copy(1), int(3)]);
    // And the container itself must still be read, not moved, into the call.
    assert_unavailable(
        "shahin_array_push",
        vec![Operand::Move(tid(), place(0)), int(7)],
    );
}

// ---- 7. non-canonical arity keeps the frozen fail-closed shape --------------
#[test]
fn b3f_07_noncanonical_growth_arity_stays_unavailable() {
    // The B3 control shape (one argument): not a recognisable growth call.
    assert_unavailable("shahin_array_push", vec![copy(0)]);
    assert_unavailable("shahin_array_grow", vec![copy(0)]);
    assert_unavailable("shahin_array_push_move", vec![copy(0), copy(3)]);
}

// ---- 8. destroy the exact element box => proven use-after-free --------------
#[test]
fn b3f_08_remove_drop_at_the_handle_index_is_rejected() {
    assert_invalidated(
        "shahin_array_remove_drop",
        vec![copy(0), int(0), int(8), drop_cb()],
    );
    // A NULL or non-constant destructor may be a no-op: the box is not proven
    // freed, so the store stays fail-closed.
    assert_unavailable(
        "shahin_array_remove_drop",
        vec![copy(0), int(0), int(8), int(0)],
    );
    assert_unavailable(
        "shahin_array_remove_drop",
        vec![copy(0), int(0), int(8), copy(4)],
    );
}

#[test]
fn b3f_09_replace_move_is_not_assumed_to_destroy_and_other_indices_stay_unavailable() {
    // `shahin_array_replace_move` returns early when src == destination, so it
    // never proves a freed box -- not even at the handle index.
    assert_unavailable(
        "shahin_array_replace_move",
        vec![copy(0), int(0), copy(3), int(8), drop_cb()],
    );
    // B3I (pin addendum): a constant index ABOVE the handle's slot destroys a
    // different box and leaves the handle where it is -- proven stable, still
    // not invalidation evidence.
    assert_stable(
        "shahin_array_remove_drop",
        2,
        vec![copy(0), int(1), int(8), drop_cb()],
    );
    assert_unavailable(
        "shahin_array_remove_drop",
        vec![copy(0), copy(3), int(8), drop_cb()],
    );
    assert_unavailable(
        "shahin_array_replace_move",
        vec![copy(0), int(1), copy(3), int(8), drop_cb()],
    );
    // Movement/overwrite mutators stay fail-closed: no free is proven.
    for symbol in [
        "shahin_array_insert_at",
        "shahin_array_remove_at",
        "shahin_array_reverse",
        "shahin_array_rotate_left",
        "shahin_array_sort",
        "shahin_array_take",
        "shahin_array_set",
        "shahin_array_copy_in",
        "shahin_array_set_owned",
    ] {
        assert_unavailable(symbol, vec![copy(0)]);
    }
}

// ---- 10. honest counters, no vacate, non-authoritative shadow --------------
#[test]
fn b3f_10_invalidation_is_not_a_vacate_and_the_shadow_stays_neutral() {
    let mir = with_effect(
        2,
        "shahin_array_remove_drop",
        vec![copy(0), int(0), int(8), drop_cb()],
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

    // HB3F / D19: the shadow reporter has no verdict authority. It records the
    // proven element destruction as neutral `unavailable` with the same reason.
    let shadow = projected_store_shadow_report(std::slice::from_ref(&mir));
    assert!(
        shadow.contains("facts=1 validated=0 unavailable=1"),
        "10: shadow must stay neutral: {shadow}"
    );
    assert!(
        shadow.contains("reason=element-destroyed-before-store:2"),
        "10: shadow must name the proven destruction: {shadow}"
    );
}
