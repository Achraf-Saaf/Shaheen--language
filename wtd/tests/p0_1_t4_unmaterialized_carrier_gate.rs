// T4 regression: a present-but-unmaterialized canonical move table must make
// the UAM/MOVE obligations Unavailable (never Accept, never silently Satisfied).
// This mirrors the legacy route (main.rs) where
// `materialized: sema_arena.move_facts_materialized` is false.
#![allow(unused)]

use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward, OwnershipInput,
};
use std::process::Command;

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

/// Legacy-route integration test (T4 follow-up): run the real driver on the
/// default (legacy) route with the move carrier forced unmaterialized by the
/// test-only injection hook `SHAHIN_INJECT_UNMATERIALIZED_MOVE=1`. The gate
/// must return Unavailable (exit 2) and never Accept. The hook can only turn
/// a materialized carrier OFF (fail-closed), never ON.
#[test]
fn t4_legacy_route_unmaterialized_carrier_is_unavailable_never_accept() {
    let fixture = format!("{}/tests/simple_test.sha", env!("CARGO_MANIFEST_DIR"));
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&fixture)
        .arg("--stop-after")
        .arg("mir")
        .arg("--dump-gate-report")
        .env("SHAHIN_INJECT_UNMATERIALIZED_MOVE", "1")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("shahin driver must run");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let combined = format!("{stdout}\n{stderr}");
    assert_eq!(
        out.status.code(),
        Some(2),
        "an unmaterialized carrier on the legacy route must exit 2 (Unavailable)\n{combined}"
    );
    assert!(
        stderr.contains("[GATE-REPORT] verdict=Unavailable"),
        "gate must report Unavailable for an unmaterialized carrier\n{combined}"
    );
    assert!(
        stderr.contains("[OWNERSHIP GATE] UNAVAILABLE"),
        "driver must surface the Unavailable channel\n{combined}"
    );
    assert!(
        !combined.contains("[GATE-REPORT] verdict=Accept"),
        "an unmaterialized carrier must never be Accepted\n{combined}"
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
