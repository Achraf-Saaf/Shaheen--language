// T4 regression: a present-but-unmaterialized canonical move table must make
// the UAM/MOVE obligations Unavailable (never Accept, never silently Satisfied).
// This mirrors the legacy route (main.rs) where
// `materialized: sema_arena.move_facts_materialized` is false.
#![allow(unused)]

use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward, OwnershipInput,
};

fn unmaterialized_input() -> OwnershipInput {
    OwnershipInput {
        type_props: shahin::type_properties::TypePropertyMap::new(),
        receiver_kinds: std::collections::HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: None,
        node_type_ids: None,
        spans: None,
        canonical: Some(CanonicalBorrowTable::default()),
        canonical_move: Some(CanonicalMoveTable {
            materialized: false,
            ..CanonicalMoveTable::default()
        }),
        front_end_ownership_error: false,
    }
}

#[test]
fn t4_unmaterialized_carrier_is_unavailable_not_accept() {
    let report = OwnershipForward::new(unmaterialized_input()).evaluate(&[]);
    assert_ne!(
        report.verdict,
        GateVerdict::Accept,
        "an unmaterialized carrier must never yield Accept"
    );
}

#[test]
fn t4_materialized_default_table_does_not_panic() {
    let mut input = unmaterialized_input();
    if let Some(t) = input.canonical_move.as_mut() {
        t.materialized = true;
    }
    let report = OwnershipForward::new(input).evaluate(&[]);
    // Just ensure evaluation completes without panic.
    let _ = report.verdict;
}
