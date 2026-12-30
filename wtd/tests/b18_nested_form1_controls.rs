// B18 (#68) -- Form 1 NESTED: `م[ف][ك] = قيمة`.
//
// Frozen basis: PREREGISTRATION_B18 (sha ade7077f…) and its implementation
// addendum (sha 8200ff57…). Measured before B18 on the B17 debug binary
// (a51f642d…): the nested `Set` fact named only the DESCRIPTOR temporary, the
// outer array/index lived only in the `shahin_array_element_handle` producer
// call, and `م[9][0]` (outer index 9 against an allocation of length 2) was
// reported as `Accept` with "0 out-of-bounds access(es)".
//
// These ten controls pin the contract that closes that hole:
//
//   * the outer face is re-derived from the shipping MIR (unique dominating
//     handle producer, no intervening writes) and the outer bound is adjudicated
//     against the outer allocation's known length;
//   * an outer out-of-bounds store is a static Reject, never a silent write;
//   * an unprovable outer index is reported (`outer-bound=unknown-seen`), not
//     invented;
//   * a laundered / boxed / ambiguous / non-dominating / depth-4 descriptor is an
//     EVIDENCE GAP with a named reason, and it loses the direct-store credit;
//   * borrow overlap is judged on the REAL face (`outer[outer_index]`), so a live
//     borrow of the stored row rejects while a different known row is disjoint;
//   * a program with no nested store keeps the byte-identical B17 reason.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use shahin::mir::{
    BorrowData, BorrowKind, BorrowOrigin, Constant, Instruction, Location, MirElementMutation,
    MirElementStoreFact, MirFunction, Mutability, Operand, Place, Projection, Rvalue, Terminator,
};
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateReport, ObligationStatus, OwnershipForward,
    OwnershipInput, OGA_ELEMENT_BORROW_CONFLICT, OGA_ELEMENT_EVIDENCE_GAP,
    OGA_ELEMENT_OUT_OF_BOUNDS,
};
use shahin::type_id::{make_compiler_type_id, CompilerTypeId};
use shahin::type_properties::TypePropertyMap;

// ── CLI harness ────────────────────────────────────────────────────────────

fn tid() -> CompilerTypeId {
    make_compiler_type_id(0)
}

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

fn compile(source: &Path, dir: &Path) -> (String, PathBuf) {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg("--dump-gate-report")
        .arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (text, dir.join("output.exe"))
}

fn run_code(artifact: &Path, dir: &Path) -> Option<i32> {
    Command::new(artifact)
        .current_dir(dir)
        .output()
        .expect("run artifact")
        .status
        .code()
}

fn reason_of(report: &str) -> &str {
    report
        .lines()
        .find(|line| line.contains("code=OGA-ELEMENT-BORROW-CONFLICT"))
        .expect("the element obligation must be reported")
}

/// The frozen counter identity (addendum A3): every bucket is a partition.
fn assert_partition(reason: &str) {
    let value = |key: &str| -> usize {
        let marker = format!("{key}=");
        let start = reason
            .find(&marker)
            .unwrap_or_else(|| panic!("{key} missing: {reason}"))
            + marker.len();
        reason[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .expect("counter value")
    };
    assert_eq!(
        value("candidates"),
        value("proven") + value("unavailable") + value("violations"),
        "B18 addendum A3: nested counters must form a partition ({reason})"
    );
}

// ── 1. an in-bounds nested store is accepted, proven, and runs ─────────────

const NESTED_IN_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ج"]]
    م[0][0] = "ب"
    اطبع(م[0][0])
    اطبع(م[1][0])
    أرجع 0
}
"#;

#[test]
fn b18_01_an_in_bounds_nested_store_is_proven_and_accepted() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "nested_in_bounds.sha", NESTED_IN_BOUNDS);
    let (report, artifact) = compile(&src, dir.path());
    assert!(
        artifact.exists(),
        "the in-bounds nested store must build: {report}"
    );
    assert!(report.contains("[GATE-REPORT] verdict=Accept"), "{report}");
    let reason = reason_of(&report);
    assert!(
        reason.contains("nested candidates=1 proven=1 unavailable=0 violations=0"),
        "B18: the outer face must be proven: {report}"
    );
    assert!(
        reason.contains("inner-bound=unknown-seen=1"),
        "B18 (D53): the descriptor's length is reported unknown, never guessed: {report}"
    );
    assert_partition(reason);
    assert_eq!(run_code(&artifact, dir.path()), Some(0), "{report}");
}

// ── 2. an outer out-of-bounds index is a static Reject ─────────────────────

const NESTED_OUTER_OUT_OF_BOUNDS: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ج"]]
    م[9][0] = "س"
    أرجع 0
}
"#;

#[test]
fn b18_02_an_outer_out_of_bounds_store_is_rejected() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(
        dir.path(),
        "nested_outer_oob.sha",
        NESTED_OUTER_OUT_OF_BOUNDS,
    );
    let (report, artifact) = compile(&src, dir.path());
    assert!(
        !artifact.exists(),
        "B18: a static Reject must not emit an artifact: {report}"
    );
    assert!(report.contains("[GATE-REPORT] verdict=Reject"), "{report}");
    assert!(
        report.contains(OGA_ELEMENT_OUT_OF_BOUNDS) && report.contains("outer index 9"),
        "B18: the rejection must name the OUTER index: {report}"
    );
    let reason = reason_of(&report);
    assert!(reason.contains("nested candidates=1"), "{report}");
    assert_partition(reason);
}

// ── 3. an unprovable outer index is reported, not invented ────────────────

const NESTED_DYNAMIC_OUTER: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"], ["ج"]]
    متغير ف = مصفوفة_طول(م)
    م[ف][0] = "س"
    أرجع 0
}
"#;

#[test]
fn b18_03_an_unprovable_outer_index_is_reported_not_guessed() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "nested_dynamic_outer.sha", NESTED_DYNAMIC_OUTER);
    let (report, artifact) = compile(&src, dir.path());
    assert!(
        artifact.exists(),
        "a dynamic outer index stays acceptable: {report}"
    );
    let reason = reason_of(&report);
    assert!(
        reason.contains("nested candidates=1") && reason.contains("outer-bound=unknown-seen=1"),
        "B18 (D52): the outer bound must be reported as unknown, with no fabricated OOB: {report}"
    );
    assert!(
        !report.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
        "an unproven index must never be a bounds violation: {report}"
    );
    assert_partition(reason);
}

// ── synthetic fixtures (gate-level, like B3/B3F/B17) ──────────────────────

fn place(local: usize) -> Place {
    Place::local_only(local)
}

fn copy(local: usize) -> Operand {
    Operand::Copy(tid(), place(local))
}

fn int(value: i64) -> Operand {
    Operand::Constant(tid(), Constant::Int(value))
}

fn call(symbol: &str, args: Vec<Operand>, destination: Option<Place>, target: usize) -> Terminator {
    Terminator::Call {
        func: Operand::Constant(tid(), Constant::String(symbol.into())),
        args,
        destination: destination.map(|place| (place, target)),
        target,
        unwind: target,
        return_type: Some(tid()),
    }
}

fn array_new(local: usize, length: i64, target: usize) -> Terminator {
    call(
        "shahin_array_new",
        vec![int(length)],
        Some(place(local)),
        target,
    )
}

fn accessor(
    symbol: &str,
    container: usize,
    index: Operand,
    handle: usize,
    target: usize,
) -> Terminator {
    call(
        symbol,
        vec![copy(container), index],
        Some(place(handle)),
        target,
    )
}

fn array_set(container: usize, index: Operand, target: usize) -> Terminator {
    call(
        "shahin_array_set",
        vec![copy(container), index, int(7)],
        None,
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

fn store_fact(descriptor: usize, index: i64, block: usize) -> MirElementStoreFact {
    MirElementStoreFact {
        array_place: Some(place(descriptor)),
        mutation: MirElementMutation::Set(int(index)),
        block,
    }
}

fn gate_input() -> OwnershipInput {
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
    OwnershipForward::new(gate_input()).evaluate(std::slice::from_ref(mir))
}

fn element(report: &GateReport) -> &shahin::ownership_gate::ObligationVerdict {
    report
        .obligations
        .iter()
        .find(|o| o.code == OGA_ELEMENT_BORROW_CONFLICT)
        .expect("the element obligation must be emitted")
}

fn assert_gap(report: &GateReport, reason: &str) {
    let obligation = element(report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Unavailable,
        "B18: {reason} must be an evidence gap, never a pass ({})",
        obligation.reason
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_EVIDENCE_GAP && d.message.contains(reason)),
        "B18: the gap must be named {reason}: {:?}",
        report.diagnostics
    );
    assert!(
        obligation
            .reason
            .contains("nested candidates=1 proven=0 unavailable=1"),
        "B18: an unproven lineage must not earn the direct-store credit ({})",
        obligation.reason
    );
    assert_partition(&obligation.reason);
}

/// outer array (2 slots) -> one handle producer -> one nested store.
fn proven_fixture(outer_index: Operand, producer: &str) -> MirFunction {
    let mut mir = new_fn(6, 4);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = accessor(producer, 0, outer_index, 1, 2);
    mir.blocks[2].terminator = array_set(1, int(0), 3);
    mir.blocks[3].terminator = ret();
    mir.element_store_facts.push(store_fact(1, 0, 2));
    mir
}

#[test]
fn b18_04_two_producers_cannot_prove_a_lineage() {
    let mut mir = new_fn(6, 5);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(1), 1, 3);
    mir.blocks[3].terminator = array_set(1, int(0), 4);
    mir.blocks[4].terminator = ret();
    mir.element_store_facts.push(store_fact(1, 0, 3));
    assert_gap(&evaluate(&mir), "nested-producer-ambiguous");
}

#[test]
fn b18_05_a_box_is_not_an_array_lvalue() {
    let mir = proven_fixture(int(0), "shahin_array_element_box");
    assert_gap(&evaluate(&mir), "nested-base-not-handle");
}

#[test]
fn b18_06_a_producer_in_one_branch_cannot_dominate_the_store() {
    let mut mir = new_fn(6, 5);
    mir.blocks[0]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), int(1))));
    mir.blocks[0].terminator = Terminator::SwitchInt {
        discr: copy(4),
        targets: vec![(0, 1)],
        otherwise: 2,
    };
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 3);
    mir.blocks[2].terminator = goto(3);
    mir.blocks[3].terminator = array_set(1, int(0), 4);
    mir.blocks[4].terminator = ret();
    mir.element_store_facts.push(store_fact(1, 0, 3));
    assert_gap(&evaluate(&mir), "nested-producer-not-dominating");
}

/// A borrow of one row of the outer array, held live across a nested store.
fn borrow_fixture(borrowed_row: u64) -> MirFunction {
    let mut mir = new_fn(6, 6);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].instructions.push(Instruction::Assign(
        place(3),
        Rvalue::Borrow(
            tid(),
            BorrowKind::Mutable,
            Place::Local {
                local: 0,
                projection: vec![Projection::ConstantIndex {
                    offset: borrowed_row,
                    min_length: borrowed_row + 1,
                    from_end: false,
                }],
            },
        ),
    ));
    mir.blocks[1].terminator = goto(2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 3);
    mir.blocks[3].terminator = array_set(1, int(0), 4);
    mir.blocks[4].terminator = goto(5);
    mir.blocks[5]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), copy(3))));
    mir.blocks[5].terminator = ret();
    mir.borrows.push(BorrowData {
        place: Place::Local {
            local: 0,
            projection: vec![Projection::ConstantIndex {
                offset: borrowed_row,
                min_length: borrowed_row + 1,
                from_end: false,
            }],
        },
        kind: BorrowKind::Mutable,
        region: 0,
        location: Location {
            block: 1,
            statement: 0,
        },
        fact: None,
        origin: BorrowOrigin::Source,
    });
    mir.element_store_facts.push(store_fact(1, 0, 3));
    mir
}

#[test]
fn b18_07_a_live_borrow_of_the_stored_row_is_a_conflict() {
    let report = evaluate(&borrow_fixture(0));
    let obligation = element(&report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Failed,
        "B18: a live borrow of the stored row is counter-evidence ({})",
        obligation.reason
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == OGA_ELEMENT_BORROW_CONFLICT),
        "B18: the conflict must be named: {:?}",
        report.diagnostics
    );
    assert!(
        obligation
            .reason
            .contains("nested candidates=1 proven=0 unavailable=0 violations=1"),
        "{}",
        obligation.reason
    );
    assert_partition(&obligation.reason);
}

#[test]
fn b18_08_a_known_different_row_is_disjoint() {
    let report = evaluate(&borrow_fixture(1));
    let obligation = element(&report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Satisfied,
        "B18: a known-different outer row is disjoint ({})",
        obligation.reason
    );
    assert!(
        obligation
            .reason
            .contains("nested candidates=1 proven=1 unavailable=0 violations=0"),
        "{}",
        obligation.reason
    );
    assert_partition(&obligation.reason);
}

#[test]
fn b18_09_a_depth_four_descriptor_stays_outside_the_slice() {
    let mut mir = new_fn(7, 6);
    mir.blocks[0].terminator = array_new(6, 2, 1);
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 6, int(0), 0, 2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 3);
    mir.blocks[3].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 4);
    mir.blocks[4].terminator = array_set(2, int(0), 5);
    mir.blocks[5].terminator = ret();
    mir.element_store_facts.push(store_fact(2, 0, 4));
    assert_gap(&evaluate(&mir), "nested-depth-outside-slice");
}

// ── 10. no nested store => byte-identical reason ──────────────────────────

const NO_NESTED_STORE: &str = r#"دالة رئيسية() -> عدد {
    متغير أرقام = [1, 2]
    أرقام[0] = 5
    أرجع أرقام[1]
}
"#;

#[test]
fn b18_10_a_program_without_a_nested_store_keeps_the_b17_reason() {
    let dir = tempfile::tempdir().expect("workspace");
    let src = workspace(dir.path(), "flat_store.sha", NO_NESTED_STORE);
    let (report, artifact) = compile(&src, dir.path());
    assert!(artifact.exists(), "the flat control must build: {report}");
    let reason = reason_of(&report);
    assert!(
        !reason.contains("nested"),
        "B18 (D55): a program with no nested store must keep the B17 reason: {reason}"
    );
    assert!(reason.contains("indexed stores checked"), "{reason}");
}
