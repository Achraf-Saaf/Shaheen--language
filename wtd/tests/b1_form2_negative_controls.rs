// B1.2 — Option B (#21) Form-2 GATE-LEVEL negative controls (PREREGISTRATION_B1 §6/§7.4).
//
// These witnesses drive the SINGLE terminal authority (`OwnershipForward::evaluate`)
// directly on synthetic shipping-MIR, isolating the element obligation
// (OGA-ELEMENT-BORROW-CONFLICT). They prove the gate — not the shadow — consumes
// `ProjectedFieldStoreFact` with bounds + borrow awareness and fails CLOSED:
//   positive  : proven identity + const index + known length + no live overlap => Satisfied
//   B5        : live borrow of the SAME element field                          => Failed (Reject)
//   B6        : disjoint const-element borrow => Satisfied; unknown index      => Unavailable
//   B8        : dynamic store index, unproven                                  => Unavailable
//   bounds    : const index >= known length                                    => Failed
//   B9        : out-of-slice field path (B2: now a 3-component path)           => Unavailable
//   B12       : forged container (producer args[0] mismatch)                   => Unavailable
//   B10/B14   : handle alias/copy inside the producer->store window            => Unavailable
//   B15       : unmodeled call inside the window                               => Unavailable
//   B22       : form-2-only function, unproven length                          => Unavailable (NOT silent Satisfied)
//   B22-orphan: element-derived field store with NO identity record            => Unavailable (NOT silent Satisfied)
//
// Every control also checks the honest full counter identity (HB1-7 / §10.5):
//   form2_checked == form2_validated + form2_unavailable + form2_violations
// and form2_checked <= form2_candidates. No counter may cover an unevaluated site.
//
// NOTE: a boxed-element borrow is refused at SOURCE level today
// (tests/srp01/probes/blocked_boxed_element_borrow.sha); B5/B6 therefore exercise
// the gate's conflict logic on synthetic MIR defensively. This is a control of the
// authority's judgement, not a claim that such a program compiles end-to-end.

use std::collections::HashMap;

use shahin::mir::{
    BorrowData, BorrowKind, BorrowOrigin, Constant, Instruction, Location, MirFunction, Mutability,
    Operand, Place, ProjectedFieldStoreFact, Projection, Rvalue, Terminator,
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
fn fld(local: usize, field: u32) -> Place {
    Place::Local {
        local,
        projection: vec![Projection::Field(field)],
    }
}
fn copy(local: usize) -> Operand {
    Operand::Copy(tid(), place(local))
}
fn int(value: i64) -> Operand {
    Operand::Constant(tid(), Constant::Int(value))
}
fn ci(offset: u64) -> Projection {
    Projection::ConstantIndex {
        offset,
        min_length: offset + 1,
        from_end: false,
    }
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
fn store(handle: usize, field: u32, value: i64) -> Instruction {
    Instruction::Assign(fld(handle, field), Rvalue::Use(tid(), int(value)))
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
    container: Operand,
    index: Operand,
    handle: usize,
    field_path: Vec<Projection>,
    producer_block: usize,
    location: Location,
) -> ProjectedFieldStoreFact {
    ProjectedFieldStoreFact {
        producer_symbol: "shahin_array_element_box".into(),
        container,
        container_is_addressable: true,
        index,
        handle_local: handle,
        producer_block,
        location,
        field_path,
        chain_note: None,
    }
}

// Minimal authority transport: empty canonical borrow table (BORROW vacuous when
// there are no Source rows), a MATERIALIZED empty move table (UAM/MOVE vacuous —
// no moves in these fixtures), no type classes registered. Context hints absent.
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
        .expect("the element obligation must ALWAYS be emitted for a form-2 candidate function")
}

// Parse a `form2 <key>=<n>` counter out of the obligation reason string.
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

// HB1-7 full honest identity + candidate bound, on every control.
fn assert_counters_honest(reason: &str) {
    let candidates = f2(reason, "candidates");
    let checked = f2(reason, "checked");
    let validated = f2(reason, "validated");
    let unavailable = f2(reason, "unavailable");
    let violations = f2(reason, "violations");
    assert_eq!(
        checked,
        validated + unavailable + violations,
        "HB1-7: checked must equal validated+unavailable+violations ({reason})"
    );
    assert!(
        checked <= candidates,
        "HB1-7: checked <= candidates ({reason})"
    );
}

fn has_diag(report: &GateReport, code: &str) -> bool {
    report.diagnostics.iter().any(|d| d.code == code)
}
fn diag_message_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

// ---- Positive control: proven identity + const index + known length, no borrow ----
// block0 array_new(local0,len2) -> block1 element_box(copy0,int0)->handle2 -> block2 store.
fn positive_fixture() -> MirFunction {
    let mut mir = new_fn(6, 3);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].instructions.push(store(2, 0, 1));
    mir.blocks[2].terminator = ret();
    mir.projected_field_store_facts.push(fact(
        copy(0),
        int(0),
        2,
        vec![Projection::Field(0)],
        1,
        Location {
            block: 2,
            statement: 0,
        },
    ));
    mir
}

#[test]
fn positive_control_form2_is_validated_and_satisfied() {
    let report = evaluate(&positive_fixture());
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "{}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "orphans"), 0);
    assert_counters_honest(&e.reason);
}

// ---- Borrow fixtures: borrow BEFORE the producer (outside the effect window),
//      holder used AFTER the store so NLL keeps it live-out at the store block. ----
// block0 array_new -> block1 [borrow holder3] -> block2 element_box -> block3 store -> block4 [use holder3].
fn borrow_fixture(borrow_place: Place, kind: BorrowKind) -> MirFunction {
    let mut mir = new_fn(6, 5);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].instructions.push(Instruction::Assign(
        place(3),
        Rvalue::Borrow(tid(), kind, borrow_place.clone()),
    ));
    mir.blocks[1].terminator = goto(2);
    mir.blocks[2].terminator = element_box(copy(0), int(0), 2, 3);
    mir.blocks[3].instructions.push(store(2, 0, 1));
    mir.blocks[3].terminator = goto(4);
    mir.blocks[4]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), copy(3))));
    mir.blocks[4].terminator = ret();
    mir.borrows.push(BorrowData {
        place: borrow_place,
        kind,
        region: 0,
        location: Location {
            block: 1,
            statement: 0,
        },
        fact: None,
        origin: BorrowOrigin::ImplicitReceiver,
    });
    mir.projected_field_store_facts.push(fact(
        copy(0),
        int(0),
        2,
        vec![Projection::Field(0)],
        2,
        Location {
            block: 3,
            statement: 0,
        },
    ));
    mir
}

#[test]
fn b5_live_borrow_of_same_element_field_is_proven_violation() {
    // Borrow of element[0].field0 (Mutable), store writes element[0].field0 => Overlap + live.
    let bp = Place::Local {
        local: 0,
        projection: vec![ci(0), Projection::Field(0)],
    };
    let report = evaluate(&borrow_fixture(bp, BorrowKind::Mutable));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Failed,
        "B5: live overlap is counter-evidence ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert!(
        has_diag(&report, OGA_ELEMENT_BORROW_CONFLICT),
        "B5 must name the conflict"
    );
    assert_counters_honest(&e.reason);
    // A Failed gate-owned obligation forces the terminal verdict to Reject.
    assert_eq!(report.verdict, GateVerdict::Reject);
}

#[test]
fn b6_disjoint_const_element_borrow_is_safe() {
    // Borrow of element[1].field0, store writes element[0].field0 => provably Disjoint.
    let bp = Place::Local {
        local: 0,
        projection: vec![ci(1), Projection::Field(0)],
    };
    let report = evaluate(&borrow_fixture(bp, BorrowKind::Mutable));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Satisfied,
        "B6: disjoint const index is safe ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_counters_honest(&e.reason);
}

#[test]
fn b6_unknown_index_borrow_cannot_be_proven_disjoint_is_unavailable() {
    // Borrow of element[local5] where local5 has no proven constant => Unknown overlap.
    let bp = Place::Local {
        local: 0,
        projection: vec![Projection::Index(5)],
    };
    let report = evaluate(&borrow_fixture(bp, BorrowKind::Shared));
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B6: unknown disjointness fails closed ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "unavailable"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "cannot be proven disjoint"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b8_dynamic_store_index_unproven_is_unavailable() {
    let mut mir = positive_fixture();
    // index becomes copy(local5); local5 has no constant definition => known_integer None.
    mir.blocks[1].terminator = element_box(copy(0), copy(5), 2, 2);
    mir.projected_field_store_facts[0].index = copy(5);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B8: no assumed index ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "unavailable"), 1);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "element index is not proven"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn bounds_violation_const_index_out_of_range_is_failed() {
    let mut mir = positive_fixture();
    mir.blocks[1].terminator = element_box(copy(0), int(5), 2, 2);
    mir.projected_field_store_facts[0].index = int(5);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Failed,
        "index 5 >= length 2 is counter-evidence ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "violations"), 1);
    assert!(has_diag(&report, OGA_ELEMENT_OUT_OF_BOUNDS));
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Reject);
}

#[test]
fn b9_truncated_field_path_is_unavailable() {
    let mut mir = positive_fixture();
    // B2 (Option B / #68, frozen D6) widened the slice to at most TWO field
    // components, so [Field0, Field1] is now INSIDE the slice. The challenge is
    // preserved by moving it to a 3-component path: depth is capped, and the
    // path must still be rejected as out-of-slice (never approximated).
    mir.projected_field_store_facts[0].field_path = vec![
        Projection::Field(0),
        Projection::Field(1),
        Projection::Field(0),
    ];
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "B9 ({})", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "field-path-outside-slice"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b12_forged_container_is_unavailable() {
    let mut mir = positive_fixture();
    // Record claims container local4, but the producer passes copy(local0).
    mir.projected_field_store_facts[0].container = copy(4);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B12 ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 0);
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "producer-container-mismatch"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b10_handle_alias_inside_window_is_unavailable() {
    // block2 copies the handle (local2) before the store in block3 => handle-use-outside-slice.
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2]
        .instructions
        .push(Instruction::Assign(place(1), Rvalue::Use(tid(), copy(2))));
    mir.blocks[2].terminator = goto(3);
    mir.blocks[3].instructions.push(store(2, 0, 1));
    mir.blocks[3].terminator = ret();
    mir.projected_field_store_facts.push(fact(
        copy(0),
        int(0),
        2,
        vec![Projection::Field(0)],
        1,
        Location {
            block: 3,
            statement: 0,
        },
    ));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B10/B14 ({})",
        e.reason
    );
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "handle-use-outside-slice"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b15_unmodeled_call_inside_window_is_unavailable() {
    // An unknown (non-array_get) call between producer and store is not assumed pure.
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].terminator = call("some_unmodeled_fn", vec![], place(1), 3);
    mir.blocks[3].instructions.push(store(2, 0, 1));
    mir.blocks[3].terminator = ret();
    mir.projected_field_store_facts.push(fact(
        copy(0),
        int(0),
        2,
        vec![Projection::Field(0)],
        1,
        Location {
            block: 3,
            statement: 0,
        },
    ));
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B15 ({})",
        e.reason
    );
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "unmodeled-call-in-window"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b22_form2_only_unproven_length_is_unavailable_not_silent_satisfied() {
    // Form-2-only function (no element_store_facts, no borrows) with a valid identity
    // chain but NO array_new => length unproven. The hollow-skip must NOT skip it.
    let mut mir = new_fn(6, 2);
    mir.blocks[0].terminator = element_box(copy(0), int(0), 2, 1);
    mir.blocks[1].instructions.push(store(2, 0, 1));
    mir.blocks[1].terminator = ret();
    mir.projected_field_store_facts.push(fact(
        copy(0),
        int(0),
        2,
        vec![Projection::Field(0)],
        0,
        Location {
            block: 1,
            statement: 0,
        },
    ));
    assert!(mir.element_store_facts.is_empty() && mir.borrows.is_empty());
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B22: form-2-only must not be silent Satisfied ({})",
        e.reason
    );
    assert_eq!(f2(&e.reason, "unavailable"), 1);
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "array length is not proven"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

#[test]
fn b22_derived_site_without_record_is_unavailable_not_silent_satisfied() {
    // An element_box producer + a field store through its handle, but NO identity
    // record at all (and no borrows / no Form-1 facts). The derived site is an
    // applicable Form-2 candidate with missing evidence (B22 / §4.5.3): the gate
    // must report an orphan gap, never a silent Satisfied.
    let mut mir = new_fn(6, 3);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = element_box(copy(0), int(0), 2, 2);
    mir.blocks[2].instructions.push(store(2, 0, 1));
    mir.blocks[2].terminator = ret();
    assert!(mir.projected_field_store_facts.is_empty());
    assert!(mir.element_store_facts.is_empty() && mir.borrows.is_empty());
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "B22-orphan: a derived field store with no record must NOT be silent Satisfied ({})",
        e.reason
    );
    assert!(
        f2(&e.reason, "orphans") >= 1,
        "the missing record must be counted as an orphan ({})",
        e.reason
    );
    assert!(diag_message_contains(
        &report,
        OGA_ELEMENT_EVIDENCE_GAP,
        "no identity record"
    ));
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}
