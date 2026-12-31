// ═══════════════════════════════════════════════════════════════════════
// #24 — CFG entry-backedge consumers: permanent regression witnesses
//
// Authority:
//   * docs/compiler/SH-UNIFICATION-01-ONE-PATH-ENGINE-PLAN.md §6.5 — the two
//     measured consumer defects of the repaired MirCfg (task #24).
//   * .temp/regress/mircfg20/postrepair/consumer_full_input_prereg.json —
//     the pre-registered prediction: entry backedge / selfloop SHOULD Reject;
//     the entry-IN reset bug predicted a whole-gate false Accept.
//   * .temp/regress/mircfg20/postrepair/consumer_full_input_results.txt —
//     the measured PRE-FIX false Accept (full synthetic authority, raw
//     pointer Copy classification, materialized empty canonical move table).
//
// Defects pinned here (both fixed in this slice):
//   1. ownership_gate.rs — THREE entry-IN sites (DblfreeState place machine,
//      collect_pointee_aliases origins, release-token evaluator) re-seeded
//      the entry from the function-initial state ALONE, ignoring processed
//      predecessor OUT states. A backedge into the entry therefore never
//      reached the entry's second visit: a loop-carried double release was
//      invisible and the gate FALSE-ACCEPTED with full authority.
//      Fix: the initial state is a virtual start-path seed JOINed with every
//      processed predecessor OUT (Call normal-return-edge transforms
//      preserved; nonentry unseeded-wait preserved).
//   2. memory_ssa.rs — an entry MemoryPhi's `incoming` is filled from real
//      CFG edges only, so the live-on-entry initial version was
//      unrepresentable. Fix: `Phi.live_on_entry: Option<MemoryVersion>`,
//      Some(initial) exactly at cfg.entry; no fake BlockId is minted.
//
// These are RAW MIR analyzer witnesses, not shipping source programs and not
// a runtime exploit claim. The shipping corpus does contain entry backedges
// (combined.sha.arena.f17 6→0, f19 7→0); the repeated-release effect there
// was NOT measured pre-fix and is not asserted here.
// ═══════════════════════════════════════════════════════════════════════

use shahin::memory_ssa::{MemoryNode, MemorySsa, MemoryVersion};
use shahin::mir::*;
use shahin::mir_cfg::MirCfg;
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, ObligationStatus, OwnershipForward,
    OwnershipInput,
};
use shahin::type_id::make_compiler_type_id;
use shahin::type_properties::{TypeProperties, TypePropertyMap};
use std::collections::HashMap;

const R1: &str = "DBLFREE-RELEASE-R1";

/// A block whose terminator releases local 0 (`shahin_free`) and continues to
/// `next`. Equal target/unwind follows the backend's normal-only call
/// convention (MIR-to-IR emits a plain call).
fn release_block(id: usize, next: usize) -> BasicBlock {
    let mut b = BasicBlock::new(id);
    b.terminator = Terminator::Call {
        func: Operand::Constant(
            make_compiler_type_id(0),
            Constant::String("shahin_free".into()),
        ),
        args: vec![Operand::Copy(
            make_compiler_type_id(0),
            Place::local_only(0),
        )],
        destination: None,
        target: next,
        unwind: next,
        return_type: None,
    };
    b
}

fn goto_block(id: usize, next: usize) -> BasicBlock {
    let mut b = BasicBlock::new(id);
    b.terminator = Terminator::Goto(next);
    b
}

/// Full synthetic authority, exactly the pre-registered probe shape: raw
/// pointer Copy classification (type id 0), explicitly empty MATERIALIZED
/// canonical move table (no Moves exist in these graphs), empty canonical
/// borrow table. Nothing here is Unavailable-by-missing-authority.
fn gate(blocks: Vec<BasicBlock>, entry: usize) -> shahin::ownership_gate::GateReport {
    let mut f = MirFunction::new();
    f.name = Some("entry_consumer_witness".into());
    f.blocks = blocks;
    f.entry = entry;
    f.param_count = 1;
    f.pointer_params = vec![0];
    f.add_local(
        make_compiler_type_id(0),
        Mutability::Mutable,
        Some("p".into()),
    );
    let cfg = MirCfg::build(&f);
    assert_eq!(cfg.entry, entry, "fixture entry must be the CFG entry");
    assert_eq!(
        cfg.reachable.len(),
        f.blocks.len(),
        "fixture must be fully reachable"
    );

    let mut props = TypePropertyMap::new();
    props.set(0, TypeProperties::copy_type());
    let input = OwnershipInput {
        type_props: props,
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
        front_end_ownership_error: false,
    };
    OwnershipForward::new(input).evaluate(&[f])
}

fn dblfree(r: &shahin::ownership_gate::GateReport) -> &shahin::ownership_gate::ObligationVerdict {
    r.obligations
        .iter()
        .find(|o| o.code == "OGA-DBLFREE")
        .expect("OGA-DBLFREE obligation must be present")
}

fn codes(r: &shahin::ownership_gate::GateReport) -> Vec<&str> {
    r.diagnostics.iter().map(|d| d.code.as_str()).collect()
}

fn return_block(id: usize) -> BasicBlock {
    let mut b = BasicBlock::new(id);
    b.terminator = Terminator::Return { value: None };
    b
}

// ── Controls: the linear axis was already correct pre-fix ────────────────

#[test]
fn linear_double_release_rejects() {
    // 0: free(p) → 1: free(p) → 2: return. Two releases of one caller token.
    let r = gate(
        vec![release_block(0, 1), release_block(1, 2), return_block(2)],
        0,
    );
    assert_eq!(r.verdict, GateVerdict::Reject);
    assert_eq!(dblfree(&r).status, ObligationStatus::Failed);
    assert!(r.dblfree_violation_count >= 1);
    assert_eq!(r.dblfree_sites_checked, 2);
    assert!(codes(&r).contains(&R1), "codes = {:?}", codes(&r));
}

#[test]
fn linear_single_release_accepts() {
    let r = gate(vec![release_block(0, 1), return_block(1)], 0);
    assert_eq!(r.verdict, GateVerdict::Accept);
    assert_eq!(dblfree(&r).status, ObligationStatus::Satisfied);
    assert_eq!(r.dblfree_violation_count, 0);
    assert_eq!(r.dblfree_sites_checked, 1);
}

#[test]
fn nonentry_selfloop_double_release_rejects() {
    // 0 → 1, 1 → 1 with free(p) at 1. The second iteration re-releases the
    // caller token. This control was ALREADY Reject pre-fix (the nonentry
    // join was correct); it pins that the fix did not regress it.
    let r = gate(vec![goto_block(0, 1), release_block(1, 1)], 0);
    assert_eq!(r.verdict, GateVerdict::Reject);
    assert_eq!(dblfree(&r).status, ObligationStatus::Failed);
    assert!(r.dblfree_violation_count >= 1);
    assert_eq!(r.dblfree_sites_checked, 1);
    assert!(codes(&r).contains(&R1), "codes = {:?}", codes(&r));
}

// ── Fix witnesses: measured FALSE ACCEPT pre-fix, must Reject now ────────

#[test]
fn entry_backedge_double_release_rejects() {
    // 0 → 1 (goto), 1 → 0 (free(p)). The backedge targets the ENTRY. Pre-fix
    // the entry re-seeded from the initial state alone, so the second visit
    // never saw the released token: whole-gate Accept (measured). The joined
    // seed must now carry the backedge OUT and judge the second release R1.
    let r = gate(vec![goto_block(0, 1), release_block(1, 0)], 0);
    assert_eq!(
        r.verdict,
        GateVerdict::Reject,
        "entry backedge double release must Reject (pre-fix false Accept); codes = {:?}",
        codes(&r)
    );
    assert_eq!(dblfree(&r).status, ObligationStatus::Failed);
    assert!(r.dblfree_violation_count >= 1);
    assert_eq!(r.dblfree_sites_checked, 1);
    assert!(codes(&r).contains(&R1), "codes = {:?}", codes(&r));
}

#[test]
fn entry_selfloop_double_release_rejects() {
    // 0 → 0 with free(p) at the entry itself. Pre-fix: false Accept.
    let r = gate(vec![release_block(0, 0)], 0);
    assert_eq!(
        r.verdict,
        GateVerdict::Reject,
        "entry selfloop double release must Reject (pre-fix false Accept); codes = {:?}",
        codes(&r)
    );
    assert_eq!(dblfree(&r).status, ObligationStatus::Failed);
    assert!(r.dblfree_violation_count >= 1);
    assert_eq!(r.dblfree_sites_checked, 1);
    assert!(codes(&r).contains(&R1), "codes = {:?}", codes(&r));
}

#[test]
fn nonzero_entry_backedge_double_release_rejects() {
    // Same witness with a NONZERO entry id. The shipping MirCfg keeps the
    // dense coordinate contract (blocks[i].id == i), so the ids stay 0,1 and
    // the ENTRY is block 1: 1 → 0 (goto), 0 → 1 (free(p)). The backedge
    // targets the entry, and the consumer fix must not assume entry == 0.
    let r = gate(vec![release_block(0, 1), goto_block(1, 0)], 1);
    assert_eq!(r.verdict, GateVerdict::Reject);
    assert_eq!(dblfree(&r).status, ObligationStatus::Failed);
    assert!(r.dblfree_violation_count >= 1);
    assert!(codes(&r).contains(&R1), "codes = {:?}", codes(&r));
}

// ── No-over-reject control: a legal alloc/release loop must stay Accept ──

#[test]
fn entry_backedge_alloc_per_iteration_accepts() {
    // 0: malloc → local1 (edge mint into 1), 1: free(local1) → 0. Every
    // iteration mints a FRESH token before releasing it, so the joined
    // backedge state must not accumulate a spurious second-release verdict.
    // This pins the soundness direction the fix could have broken.
    let mut alloc = BasicBlock::new(0);
    alloc.terminator = Terminator::Call {
        func: Operand::Constant(
            make_compiler_type_id(0),
            Constant::String("shahin_malloc".into()),
        ),
        args: vec![],
        destination: Some((Place::local_only(1), 1)),
        target: 1,
        unwind: 1,
        return_type: None,
    };
    let mut free = BasicBlock::new(1);
    free.terminator = Terminator::Call {
        func: Operand::Constant(
            make_compiler_type_id(0),
            Constant::String("shahin_free".into()),
        ),
        args: vec![Operand::Copy(
            make_compiler_type_id(0),
            Place::local_only(1),
        )],
        destination: None,
        target: 0,
        unwind: 0,
        return_type: None,
    };

    let mut f = MirFunction::new();
    f.name = Some("alloc_loop_witness".into());
    f.blocks = vec![alloc, free];
    f.entry = 0;
    f.param_count = 1;
    f.pointer_params = vec![0];
    f.add_local(
        make_compiler_type_id(0),
        Mutability::Mutable,
        Some("p".into()),
    );
    f.add_local(
        make_compiler_type_id(0),
        Mutability::Mutable,
        Some("h".into()),
    );
    let mut props = TypePropertyMap::new();
    props.set(0, TypeProperties::copy_type());
    let input = OwnershipInput {
        type_props: props,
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
        front_end_ownership_error: false,
    };
    let r = OwnershipForward::new(input).evaluate(&[f]);
    assert_eq!(
        r.verdict,
        GateVerdict::Accept,
        "a fresh-mint-per-iteration release loop is legal; codes = {:?}",
        codes(&r)
    );
    assert_eq!(dblfree(&r).status, ObligationStatus::Satisfied);
    assert_eq!(r.dblfree_violation_count, 0);
}

// ── MemorySSA: the entry phi must carry the live-on-entry initial version ─

fn selfloop_assign_function(entry: usize) -> MirFunction {
    let mut f = MirFunction::new();
    f.entry = entry;
    f.add_local(make_compiler_type_id(0), Mutability::Mutable, None);
    let mut b = goto_block(entry, entry);
    b.instructions.push(Instruction::Assign(
        Place::local_only(0),
        Rvalue::Use(
            make_compiler_type_id(0),
            Operand::Constant(make_compiler_type_id(0), Constant::Int(1)),
        ),
    ));
    f.blocks = vec![b];
    f
}

#[test]
fn memoryssa_entry_phi_carries_live_on_entry_initial_version() {
    let f = selfloop_assign_function(0);
    let cfg = MirCfg::build(&f);
    assert!(
        cfg.dom_frontier[&0].contains(&0),
        "the entry selfloop must place a phi at the entry"
    );
    let mssa = MemorySsa::build(&f, &cfg);
    let phi_id = mssa.block_phis[&0];
    match &mssa.nodes[&phi_id] {
        MemoryNode::Phi {
            incoming,
            live_on_entry,
            ..
        } => {
            // The initial version is the FIRST fresh version (0) and must be
            // representable WITHOUT a fake predecessor BlockId.
            assert_eq!(
                *live_on_entry,
                Some(MemoryVersion(0)),
                "entry phi must carry the live-on-entry initial version"
            );
            // The real backedge still contributes its post-Assign version,
            // and the initial version is NOT smuggled in as a fake edge.
            assert!(
                incoming.iter().any(|(b, v)| *b == 0 && v.0 != 0),
                "backedge incoming missing: {incoming:?}"
            );
            assert!(
                !incoming.iter().any(|(_, v)| v.0 == 0),
                "initial version must not appear as a fake CFG edge: {incoming:?}"
            );
        }
        other => panic!("entry phi missing, got {other:?}"),
    }
}

#[test]
fn memoryssa_nonentry_phi_has_no_live_on_entry() {
    // 0 → 1, 1 → 1 with an Assign at 1: the phi is at the NONENTRY loop
    // header, so live_on_entry must be None (the initial version reaches it
    // through the real 0 → 1 edge, not through a virtual start path).
    let mut f = MirFunction::new();
    f.entry = 0;
    f.add_local(make_compiler_type_id(0), Mutability::Mutable, None);
    let mut header = goto_block(1, 1);
    header.instructions.push(Instruction::Assign(
        Place::local_only(0),
        Rvalue::Use(
            make_compiler_type_id(0),
            Operand::Constant(make_compiler_type_id(0), Constant::Int(1)),
        ),
    ));
    f.blocks = vec![goto_block(0, 1), header];
    let cfg = MirCfg::build(&f);
    let mssa = MemorySsa::build(&f, &cfg);
    let phi_id = mssa.block_phis[&1];
    match &mssa.nodes[&phi_id] {
        MemoryNode::Phi {
            incoming,
            live_on_entry,
            ..
        } => {
            assert_eq!(
                *live_on_entry, None,
                "nonentry phi must not claim a start path"
            );
            assert!(
                incoming.iter().any(|(b, _)| *b == 0),
                "the real entry edge must feed the phi: {incoming:?}"
            );
        }
        other => panic!("nonentry phi missing, got {other:?}"),
    }
}
