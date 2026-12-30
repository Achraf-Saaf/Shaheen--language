// T1 regression: the gate-level `front_end_ownership_error` check is the
// single source of truth for fail-closed. The driver no longer re-derives or
// overrides the verdict. These tests prove the gate alone flips a vacuous
// Accept to Reject when the front end already rejected the program.
#![allow(unused)]

use shahin::ownership_gate::{GateVerdict, OwnershipForward, OwnershipInput};

fn empty_input(front_end_ownership_error: bool) -> OwnershipInput {
    OwnershipInput {
        type_props: shahin::type_properties::TypePropertyMap::new(),
        receiver_kinds: std::collections::HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable::default()),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable::default()),
        front_end_ownership_error,
    }
}

#[test]
fn t1_front_end_ownership_error_flips_vacuous_accept_to_reject() {
    let report = OwnershipForward::new(empty_input(true)).evaluate(&[]);
    // Safety property: a front-end ownership error must never leave the gate
    // in Accept, regardless of whether canonical evidence is otherwise present.
    assert_ne!(
        report.verdict,
        GateVerdict::Accept,
        "gate must not Accept when front_end_ownership_error is set"
    );
}

#[test]
fn t1_no_front_end_error_leaves_vacuous_verdict() {
    let report = OwnershipForward::new(empty_input(false)).evaluate(&[]);
    // Without a front-end error, the vacuous case is not Rejected by this rule.
    assert_ne!(
        report.verdict,
        GateVerdict::Reject,
        "gate must not Reject when front_end_ownership_error is false"
    );
}
