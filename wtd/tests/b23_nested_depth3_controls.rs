//! B23 controls for exactly depth-3 whole-element stores.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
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

const DEPTH3_SAFE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<مصفوفة<نص>>> = [[["أ"]], [["ج"]]]
    م[0][0][0] = "ب"
    اطبع(م[0][0][0])
    اطبع(م[1][0][0])
    أرجع 0
}
"#;

const DEPTH3_OUTER_OOB: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<مصفوفة<نص>>> = [[["أ"]], [["ج"]]]
    م[9][0][0] = "س"
    أرجع 0
}
"#;

const DEPTH3_MIDDLE_OOB: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<مصفوفة<نص>>> = [[["أ"]], [["ج"]]]
    م[0][9][0] = "س"
    أرجع 0
}
"#;

const DEPTH3_INNER_OOB: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<مصفوفة<نص>>> = [[["أ"]], [["ج"]]]
    م[0][0][9] = "س"
    أرجع 0
}
"#;

const DEPTH3_ARENA_STORE: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<مصفوفة<نص>>> = [[["أ"]], [["ج"]]]
    م[0][0][0] = "ب"
    أرجع 0
}
"#;

struct Compilation {
    dir: tempfile::TempDir,
    code: i32,
    text: String,
}

impl Compilation {
    fn artifact(&self) -> PathBuf {
        self.dir.path().join("output.exe")
    }
}

fn compile(source: &str, name: &str, arena: bool, stop_at_mir: bool) -> Compilation {
    let dir = tempfile::tempdir().expect("B23 workspace");
    let source_path = dir.path().join(name);
    fs::write(&source_path, source).expect("write B23 source");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source_path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        command.arg("--arena");
    }
    if stop_at_mir {
        command.args(["--stop-after", "mir"]);
    }
    let output = command.output().expect("run Shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Compilation {
        dir,
        code: output.status.code().unwrap_or(-99),
        text,
    }
}

fn run(compiled: &Compilation) -> std::process::Output {
    Command::new(compiled.artifact())
        .current_dir(compiled.dir.path())
        .output()
        .expect("run B23 artifact")
}

fn reason_of(report: &str) -> &str {
    report
        .lines()
        .find(|line| line.contains("code=OGA-ELEMENT-BORROW-CONFLICT"))
        .expect("element obligation must be reported")
}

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
        "B23 nested counters must form a partition: {reason}"
    );
}

fn assert_accept(compiled: &Compilation, control: &str) {
    assert_eq!(
        compiled.code, 0,
        "{control} must compile: {}",
        compiled.text
    );
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "{control} must be accepted: {}",
        compiled.text
    );
}

fn assert_proven(reason: &str, outer_unknown: usize) {
    assert!(
        reason.contains("nested candidates=1 proven=1 unavailable=0 violations=0"),
        "{reason}"
    );
    assert!(
        reason.contains(&format!("outer-bound=unknown-seen={outer_unknown}")),
        "{reason}"
    );
    assert!(reason.contains("middle-bound=unknown-seen=1"), "{reason}");
    assert!(reason.contains("inner-bound=unknown-seen=1"), "{reason}");
    assert_partition(reason);
}

#[test]
fn b23_01_legacy_depth_three_store_runs() {
    let compiled = compile(DEPTH3_SAFE, "depth3_safe.sha", false, false);
    assert_accept(&compiled, "C1");
    let reason = reason_of(&compiled.text);
    assert_proven(reason, 0);
    assert!(
        !compiled.text.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
        "{}",
        compiled.text
    );
    let output = run(&compiled);
    assert_eq!(output.status.code(), Some(0), "{}", compiled.text);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines, vec!["ب", "ج"], "{stdout}");
}

#[test]
fn b23_02_legacy_outer_out_of_bounds_is_rejected() {
    let compiled = compile(DEPTH3_OUTER_OOB, "depth3_outer_oob.sha", false, false);
    assert_ne!(compiled.code, 0, "{}", compiled.text);
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Reject"),
        "{}",
        compiled.text
    );
    assert!(
        compiled.text.contains(OGA_ELEMENT_OUT_OF_BOUNDS)
            && compiled.text.contains("outer index 9"),
        "{}",
        compiled.text
    );
    assert!(!compiled.artifact().exists(), "{}", compiled.text);
    let reason = reason_of(&compiled.text);
    assert!(
        reason.contains("nested candidates=1 proven=0 unavailable=0 violations=1"),
        "{reason}"
    );
    assert_partition(reason);
}

#[test]
fn b23_03_middle_and_inner_bounds_remain_explicitly_unknown() {
    for (source, name) in [
        (DEPTH3_MIDDLE_OOB, "depth3_middle_oob.sha"),
        (DEPTH3_INNER_OOB, "depth3_inner_oob.sha"),
    ] {
        let compiled = compile(source, name, false, true);
        assert_accept(&compiled, name);
        let reason = reason_of(&compiled.text);
        assert_proven(reason, 0);
        assert!(
            !compiled.text.contains(OGA_ELEMENT_OUT_OF_BOUNDS),
            "{}",
            compiled.text
        );
        assert!(!compiled.artifact().exists(), "{}", compiled.text);
    }
}

fn tid() -> CompilerTypeId {
    make_compiler_type_id(0)
}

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
        .find(|obligation| obligation.code == OGA_ELEMENT_BORROW_CONFLICT)
        .expect("element obligation must be emitted")
}

fn assert_gap(report: &GateReport, reason: &str) {
    let obligation = element(report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Unavailable,
        "{}",
        obligation.reason
    );
    assert!(
        report.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == OGA_ELEMENT_EVIDENCE_GAP && diagnostic.message.contains(reason)
        }),
        "{report:?}"
    );
    assert!(
        obligation
            .reason
            .contains("nested candidates=1 proven=0 unavailable=1"),
        "{}",
        obligation.reason
    );
    assert_partition(&obligation.reason);
}

fn depth3_fixture(outer_index: Operand) -> MirFunction {
    let mut mir = new_fn(6, 5);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 0, outer_index, 1, 2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 3);
    mir.blocks[3].terminator = array_set(2, int(0), 4);
    mir.blocks[4].terminator = ret();
    mir.element_store_facts.push(store_fact(2, 0, 3));
    mir
}

#[test]
fn b23_04_synthetic_depth_three_lineage_is_proven() {
    let report = evaluate(&depth3_fixture(int(0)));
    let obligation = element(&report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Satisfied,
        "{}",
        obligation.reason
    );
    assert_proven(&obligation.reason, 0);
}

#[test]
fn b23_05_dynamic_outer_index_is_reported_unknown() {
    let report = evaluate(&depth3_fixture(copy(4)));
    let obligation = element(&report);
    assert_eq!(
        obligation.status,
        ObligationStatus::Satisfied,
        "{}",
        obligation.reason
    );
    assert_proven(&obligation.reason, 1);
    assert!(!report
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == OGA_ELEMENT_OUT_OF_BOUNDS));
}

#[test]
fn b23_06_ambiguous_middle_producer_is_unavailable() {
    let mut mir = new_fn(6, 6);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 3);
    mir.blocks[3].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 4);
    mir.blocks[4].terminator = array_set(2, int(0), 5);
    mir.blocks[5].terminator = ret();
    mir.element_store_facts.push(store_fact(2, 0, 4));
    assert_gap(&evaluate(&mir), "nested-producer-ambiguous");
}

#[test]
fn b23_07_non_dominating_middle_producer_is_unavailable() {
    let mut mir = new_fn(8, 7);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1].terminator = Terminator::SwitchInt {
        discr: copy(7),
        targets: vec![(0, 2)],
        otherwise: 3,
    };
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 4);
    mir.blocks[3].terminator = goto(4);
    mir.blocks[4].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 5);
    mir.blocks[5].terminator = array_set(2, int(0), 6);
    mir.blocks[6].terminator = ret();
    mir.element_store_facts.push(store_fact(2, 0, 5));
    assert_gap(&evaluate(&mir), "nested-producer-not-dominating");
}

#[test]
fn b23_08_written_outer_index_is_unavailable() {
    let mut mir = new_fn(6, 5);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    mir.blocks[1]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), int(0))));
    mir.blocks[1].terminator = accessor("shahin_array_element_handle", 0, copy(4), 1, 2);
    mir.blocks[2]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), int(1))));
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 3);
    mir.blocks[3].terminator = array_set(2, int(0), 4);
    mir.blocks[4].terminator = ret();
    mir.element_store_facts.push(store_fact(2, 0, 3));
    assert_gap(&evaluate(&mir), "nested-index-written");
}

fn indexed_place(indices: &[u64]) -> Place {
    Place::Local {
        local: 0,
        projection: indices
            .iter()
            .map(|offset| Projection::ConstantIndex {
                offset: *offset,
                min_length: *offset + 1,
                from_end: false,
            })
            .collect(),
    }
}

fn borrow_fixture(borrowed_middle: u64) -> MirFunction {
    let mut mir = new_fn(6, 8);
    mir.blocks[0].terminator = array_new(0, 2, 1);
    let borrowed = indexed_place(&[0, borrowed_middle, 0]);
    mir.blocks[1].instructions.push(Instruction::Assign(
        place(3),
        Rvalue::Borrow(tid(), BorrowKind::Mutable, borrowed.clone()),
    ));
    mir.blocks[1].terminator = goto(2);
    mir.blocks[2].terminator = accessor("shahin_array_element_handle", 0, int(0), 1, 3);
    mir.blocks[3].terminator = accessor("shahin_array_element_handle", 1, int(0), 2, 4);
    mir.blocks[4].terminator = array_set(2, int(0), 5);
    mir.blocks[5].terminator = goto(6);
    mir.blocks[6]
        .instructions
        .push(Instruction::Assign(place(4), Rvalue::Use(tid(), copy(3))));
    mir.blocks[6].terminator = goto(7);
    mir.blocks[7].terminator = ret();
    mir.borrows.push(BorrowData {
        place: borrowed,
        kind: BorrowKind::Mutable,
        region: 0,
        location: Location {
            block: 1,
            statement: 0,
        },
        fact: None,
        origin: BorrowOrigin::Source,
    });
    mir.element_store_facts.push(store_fact(2, 0, 4));
    mir
}

#[test]
fn b23_09_full_path_borrow_overlap_is_adjudicated() {
    let conflict = evaluate(&borrow_fixture(0));
    let obligation = element(&conflict);
    assert_eq!(
        obligation.status,
        ObligationStatus::Failed,
        "{}",
        obligation.reason
    );
    assert!(
        conflict
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == OGA_ELEMENT_BORROW_CONFLICT),
        "{conflict:?}"
    );
    assert!(
        obligation
            .reason
            .contains("nested candidates=1 proven=0 unavailable=0 violations=1"),
        "{}",
        obligation.reason
    );
    assert_partition(&obligation.reason);

    let disjoint = evaluate(&borrow_fixture(1));
    let obligation = element(&disjoint);
    assert_eq!(
        obligation.status,
        ObligationStatus::Satisfied,
        "{}",
        obligation.reason
    );
    assert_proven(&obligation.reason, 0);
}

#[test]
fn b23_10_arena_depth_three_store_remains_a_lowering_refusal() {
    let compiled = compile(DEPTH3_ARENA_STORE, "depth3_arena.sha", true, false);
    assert_ne!(compiled.code, 0, "{}", compiled.text);
    assert!(
        compiled
            .text
            .contains("AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE"),
        "{}",
        compiled.text
    );
    assert!(
        !compiled.text.contains("[GATE-REPORT]"),
        "{}",
        compiled.text
    );
    assert!(!compiled.artifact().exists(), "{}", compiled.text);
}
