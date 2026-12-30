// B1b (#21) -- Option B Form-2 LOOP-COUNTER BOUNDS GATE-LEVEL controls.
//
// PREREGISTRATION_B1B section 6: eight binding controls that isolate the one
// capability B1b restores (frozen decisions D14-D18) on the SINGLE terminal
// authority (`OwnershipForward::evaluate`), using synthetic shipping MIR in the
// B1/B2/B3 style. They prove:
//   * a canonical constant-bounded loop counter is proven by induction and the
//     projected store is validated (`i <= K` and `i < K` inside the length);
//   * a proven range that reaches the array length is NOT a proven violation
//     and stays fail-closed `Unavailable` (D16);
//   * every non-canonical shape (step != 1, bad/negative init, dynamic or
//     bypassed guard, counter rewritten between guard and store, counter
//     written or moved behind an Assign-less terminator such as inline asm)
//     stays `Unavailable` with the existing B1 reason text;
//   * a borrow on the same container root is never assumed disjoint from a
//     range index (D17);
//   * counters stay honest (`checked == validated + unavailable + violations`,
//     `checked <= candidates`, `vacates <= validated`) in every control.
//
// The synthetic loop mirrors the SHIPPING (post-optimize) shape measured in
// `target/srp01-mir/indexed_field_store.Legacy.mir` and the end-to-end probe:
// init block, guard block, producer body, and a store block that also carries
// the temp-mediated unit step AFTER the store.

use std::collections::HashMap;

use shahin::mir::{
    BinaryOp, BorrowData, BorrowKind, BorrowOrigin, Constant, InlineAsmOperand, Instruction,
    Location, MirFunction, Mutability, Operand, Place, ProjectedFieldStoreFact, Projection, Rvalue,
    Terminator,
};
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateReport, GateVerdict, ObligationStatus,
    ObligationVerdict, OwnershipForward, OwnershipInput, OGA_ELEMENT_BORROW_CONFLICT,
    OGA_ELEMENT_EVIDENCE_GAP,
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
fn copy(local: usize) -> Operand {
    Operand::Copy(tid(), place(local))
}
fn int(value: i64) -> Operand {
    Operand::Constant(tid(), Constant::Int(value))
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
    Instruction::Assign(
        Place::Local {
            local: handle,
            projection: vec![Projection::Field(field)],
        },
        Rvalue::Use(tid(), int(value)),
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

// Locals: 0 container, 2 handle, 4 counter, 5 guard temp, 6 step const,
// 7 step result, 8 spare (dynamic-guard / bad-init controls).
const CONTAINER: usize = 0;
const HANDLE: usize = 2;
const COUNTER: usize = 4;
const GUARD_TEMP: usize = 5;

fn fact() -> ProjectedFieldStoreFact {
    ProjectedFieldStoreFact {
        producer_symbol: "shahin_array_element_box".into(),
        container: copy(CONTAINER),
        container_is_addressable: true,
        index: copy(COUNTER),
        handle_local: HANDLE,
        producer_block: 3,
        location: Location {
            block: 4,
            statement: 0,
        },
        field_path: vec![Projection::Field(1)],
        chain_note: None,
    }
}

// Canonical loop:
//   block0 array_new(local0, len 3) -> 1
//   block1 counter = 0 -> 2
//   block2 guard = (counter <= 2); SwitchInt(guard, [(1,3)], otherwise 5)
//   block3 element_box(local0, counter) -> handle2, target 4
//   block4 handle2[Field1] = 42; t6 = 1; t7 = counter + t6; counter = t7 -> 2
//   block5 return
fn loop_fixture() -> MirFunction {
    let mut mir = new_fn(9, 6);
    mir.blocks[0].terminator = array_new(CONTAINER, 3, 1);
    mir.blocks[1].instructions.push(Instruction::Assign(
        place(COUNTER),
        Rvalue::Use(tid(), int(0)),
    ));
    mir.blocks[1].terminator = goto(2);
    mir.blocks[2].instructions.push(Instruction::Assign(
        place(GUARD_TEMP),
        Rvalue::BinaryOp(tid(), BinaryOp::Le, copy(COUNTER), int(2)),
    ));
    mir.blocks[2].terminator = Terminator::SwitchInt {
        discr: copy(GUARD_TEMP),
        targets: vec![(1, 3)],
        otherwise: 5,
    };
    mir.blocks[3].terminator = element_box(copy(CONTAINER), copy(COUNTER), HANDLE, 4);
    mir.blocks[4].instructions.push(store(HANDLE, 1, 42));
    // Temp-mediated unit step, merged into the store block after the store.
    mir.blocks[4]
        .instructions
        .push(Instruction::Assign(place(6), Rvalue::Use(tid(), int(1))));
    mir.blocks[4].instructions.push(Instruction::Assign(
        place(7),
        Rvalue::BinaryOp(tid(), BinaryOp::Add, copy(COUNTER), copy(6)),
    ));
    mir.blocks[4].instructions.push(Instruction::Assign(
        place(COUNTER),
        Rvalue::Use(tid(), copy(7)),
    ));
    mir.blocks[4].terminator = goto(2);
    mir.blocks[5].terminator = ret();
    mir.projected_field_store_facts.push(fact());
    mir
}

fn with_guard(mut mir: MirFunction, op: BinaryOp, bound: Operand) -> MirFunction {
    mir.blocks[2].instructions[0] = Instruction::Assign(
        place(GUARD_TEMP),
        Rvalue::BinaryOp(tid(), op, copy(COUNTER), bound),
    );
    mir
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
        "HB1B-6: checked must equal validated+unavailable+violations ({reason})"
    );
    assert!(
        checked <= candidates,
        "HB1B-6: checked <= candidates ({reason})"
    );
    assert!(
        vacates <= validated,
        "HB1B-6: vacates <= validated ({reason})"
    );
}

fn diag_contains(report: &GateReport, code: &str, needle: &str) -> bool {
    report
        .diagnostics
        .iter()
        .any(|d| d.code == code && d.message.contains(needle))
}

fn assert_validated(report: &GateReport) {
    let e = elem(report);
    assert_eq!(e.status, ObligationStatus::Satisfied, "{}", e.reason);
    assert_eq!(f2(&e.reason, "candidates"), 1);
    assert_eq!(f2(&e.reason, "checked"), 1);
    assert_eq!(f2(&e.reason, "validated"), 1);
    assert_eq!(f2(&e.reason, "unavailable"), 0);
    assert_eq!(f2(&e.reason, "violations"), 0);
    assert_eq!(f2(&e.reason, "vacates"), 0);
    assert_counters_honest(&e.reason);
    assert_eq!(report.verdict, GateVerdict::Accept);
}

fn assert_unavailable(report: &GateReport, needle: &str, label: &str) {
    let e = elem(report);
    assert_eq!(
        e.status,
        ObligationStatus::Unavailable,
        "{label}: {}",
        e.reason
    );
    assert_eq!(f2(&e.reason, "validated"), 0, "{label}");
    assert_eq!(f2(&e.reason, "violations"), 0, "{label}");
    assert_eq!(f2(&e.reason, "unavailable"), 1, "{label}");
    assert!(
        diag_contains(report, OGA_ELEMENT_EVIDENCE_GAP, needle),
        "{label}: expected gap `{needle}` in {:?}",
        report.diagnostics
    );
    assert_counters_honest(&e.reason);
    assert_ne!(
        report.verdict,
        GateVerdict::Reject,
        "{label}: no counter-evidence claimed"
    );
}

// ---- 1. `i <= 2` inside length 3 is proven and validated -------------------
#[test]
fn b1b_01_inclusive_bound_inside_length_is_validated() {
    assert_validated(&evaluate(&loop_fixture()));
}

// ---- 2. `i < 3` inside length 3 is proven and validated --------------------
#[test]
fn b1b_02_exclusive_bound_inside_length_is_validated() {
    let mir = with_guard(loop_fixture(), BinaryOp::Lt, int(3));
    assert_validated(&evaluate(&mir));
}

// ---- 3. a range reaching the length is Unavailable, never Reject -----------
#[test]
fn b1b_03_bound_at_or_past_length_is_unavailable() {
    let inclusive = with_guard(loop_fixture(), BinaryOp::Le, int(3));
    assert_unavailable(
        &evaluate(&inclusive),
        "is not proven within array length 3",
        "3: i <= 3 with length 3",
    );
    let exclusive = with_guard(loop_fixture(), BinaryOp::Lt, int(4));
    assert_unavailable(
        &evaluate(&exclusive),
        "is not proven within array length 3",
        "3: i < 4 with length 3",
    );
}

// ---- 4. a step other than +1 is not a canonical counter --------------------
#[test]
fn b1b_04_step_not_one_is_unavailable() {
    let mut mir = loop_fixture();
    mir.blocks[4].instructions[1] = Instruction::Assign(place(6), Rvalue::Use(tid(), int(2)));
    assert_unavailable(&evaluate(&mir), "element index is not proven", "4: step +2");

    // (b) the `+1` temp also has an Assign-less definition: a call before the
    // loop writes its result into the same local. The step is then not
    // provably `i + 1`, so the definition walk must see call destinations
    // (fail-closed). The call stays outside the effect window so the reason
    // under test is the induction, not the window.
    let mut shadowed = loop_fixture();
    let shadow = shadowed.add_block();
    shadowed.blocks[1].terminator = call("shadow_step", vec![], place(6), shadow);
    shadowed.blocks[shadow].terminator = goto(2);
    assert_unavailable(
        &evaluate(&shadowed),
        "element index is not proven",
        "4: +1 temp also written by a call destination",
    );
}

// ---- 5. a non-constant, negative or undominated init has no base -----------
#[test]
fn b1b_05_bad_or_negative_init_is_unavailable() {
    let mut negative = loop_fixture();
    negative.blocks[1].instructions[0] =
        Instruction::Assign(place(COUNTER), Rvalue::Use(tid(), int(-1)));
    assert_unavailable(
        &evaluate(&negative),
        "element index is not proven",
        "5: init -1",
    );

    let mut dynamic = loop_fixture();
    dynamic.blocks[1].instructions[0] =
        Instruction::Assign(place(COUNTER), Rvalue::Use(tid(), copy(8)));
    assert_unavailable(
        &evaluate(&dynamic),
        "element index is not proven",
        "5: init from an undefined local",
    );

    // (c) the constant base sits INSIDE the loop body, after the store, so no
    // path establishes it before the first guard test: the induction has no
    // base case and the range must stay Unavailable.
    let mut no_base = loop_fixture();
    let init = no_base.blocks[1].instructions.remove(0);
    no_base.blocks[4].instructions.push(init);
    assert_unavailable(
        &evaluate(&no_base),
        "element index is not proven",
        "5: base not established on every path to the guard",
    );
}

// ---- 6. a bypassed or dynamic guard is not a proof -------------------------
#[test]
fn b1b_06_guard_bypass_or_dynamic_guard_is_unavailable() {
    // (a) the guard's false edge jumps around the guard back into the body, so
    // a path reaches the store without crossing the true edge.
    let mut bypass = loop_fixture();
    bypass.blocks[5].terminator = goto(3);
    assert_unavailable(
        &evaluate(&bypass),
        "element index is not proven",
        "6: bypassing path into the body",
    );

    // (b) the upper bound is a dynamic local, not a constant.
    let dynamic = with_guard(loop_fixture(), BinaryOp::Le, copy(8));
    assert_unavailable(
        &evaluate(&dynamic),
        "element index is not proven",
        "6: dynamic comparison",
    );

    // (c) inline assembly can write the counter through an Out place with no
    // Assign to inspect, so it leaves the frozen shape even with a canonical
    // guard and bound.
    let mut asm_write = loop_fixture();
    let after_asm = asm_write.add_block();
    asm_write.blocks[1].terminator = Terminator::InlineAsm {
        template: String::new(),
        operands: vec![InlineAsmOperand::Out {
            reg: "r".into(),
            place: Some(place(COUNTER)),
            is_rw: false,
        }],
        is_volatile: false,
        target: after_asm,
        unwind: None,
    };
    asm_write.blocks[after_asm].terminator = goto(2);
    assert_unavailable(
        &evaluate(&asm_write),
        "element index is not proven",
        "6: inline asm writes the counter",
    );
}

// ---- 7. a counter rewrite between guard and store is Unavailable -----------
#[test]
fn b1b_07_counter_rewritten_between_guard_and_store_is_unavailable() {
    // Insert a counter step between the producer and the store. The identity
    // window already refuses an index write, and the range proof must never
    // paper over it: the verdict is Unavailable, never Accept.
    let mut mir = loop_fixture();
    let rewrite = mir.add_block();
    mir.blocks[3].terminator = element_box(copy(CONTAINER), copy(COUNTER), HANDLE, rewrite);
    mir.blocks[rewrite].instructions.push(Instruction::Assign(
        place(COUNTER),
        Rvalue::BinaryOp(tid(), BinaryOp::Add, copy(COUNTER), int(1)),
    ));
    mir.blocks[rewrite].terminator = goto(4);
    let report = evaluate(&mir);
    let e = elem(&report);
    assert_eq!(e.status, ObligationStatus::Unavailable, "7: {}", e.reason);
    assert_eq!(f2(&e.reason, "validated"), 0, "7");
    assert_eq!(f2(&e.reason, "violations"), 0, "7");
    assert_counters_honest(&e.reason);
    assert_ne!(report.verdict, GateVerdict::Accept);
}

// ---- 8. a borrow on the same container root is never assumed disjoint ------
#[test]
fn b1b_08_borrow_on_same_container_root_is_unavailable() {
    let borrow_place = Place::Local {
        local: CONTAINER,
        projection: vec![Projection::ConstantIndex {
            offset: 1,
            min_length: 2,
            from_end: false,
        }],
    };
    let mut mir = loop_fixture();
    mir.blocks[1].instructions.insert(
        0,
        Instruction::Assign(
            place(8),
            Rvalue::Borrow(tid(), BorrowKind::Shared, borrow_place.clone()),
        ),
    );
    mir.borrows.push(BorrowData {
        place: borrow_place,
        kind: BorrowKind::Shared,
        region: 0,
        location: Location {
            block: 1,
            statement: 0,
        },
        fact: None,
        origin: BorrowOrigin::ImplicitReceiver,
    });
    assert_unavailable(
        &evaluate(&mir),
        "cannot be proven disjoint",
        "8: same-root borrow",
    );
}
