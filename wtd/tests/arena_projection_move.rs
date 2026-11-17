//! AO-PROJECTION-MOVE-CARRIER-01 — a projected (partial-field) move on the Arena
//! pipeline, end to end.
//!
//! The transfer itself was rejected at lowering for years
//! (`AO-SH-OWNSEC-S6-PROJECTION-GUARD-01`, Option A) because the Arena MIR shipped
//! an *unconditional whole-root* `Drop` for every local: with that schedule a
//! partial move really does leave the moved-out cell aliased by the root's
//! destroy, and the ratified DBLFREE table gives projection moves no exemption
//! (`src/ownership_gate.rs:257` — `Consumed(partial) → Drop(covering place) → R2`).
//! The rejection was correct about the schedule and wrong about the language.
//!
//! What was missing was not a rule change but the pass the legacy path has always
//! run: `drop_elaboration` (legacy: `src/ast_to_mir.rs:1037`, committed at `S*` by
//! `commit_drop_schedule` at `:1113`). Elaboration rewrites the covering
//! `Drop(س)` of a partially moved aggregate into the residual per-field drops, so
//! the moved cell is never destroyed a second time — the evidence changes shape
//! instead of the rule being bent. The Arena path ran no elaboration at all, which
//! is also why `MirFunction::struct_layouts` was empty there.
//!
//! These cells drive the same sequence `main.rs` runs for `--arena`
//! (lower → attach layouts → elaborate → commit the schedule → gate) and assert
//! the verdict, the MIR shape, and the two shapes that stay rejected: a nested
//! projection (the intermediate field's destroy still covers the moved cell) and
//! an element projection (the backend nulls `Field` paths only).
//!
//! Runtime witness: `.temp/probe63/proj_move.sha` compiled with `--arena` exits
//! `0`; `--arena` runs the binary, so an exit code of `0` is the program's own
//! return value, and a real double free would surface as
//! `STATUS_HEAP_CORRUPTION (0xc0000374)` rather than a clean exit.
//!
//! That exit code is evidence about MEMORY only, not about output. Measured
//! 2026-11-03 on the same source, both pipelines returning `0`:
//!   * legacy (`output.exe` from the default CLI) prints `30` then the moved
//!     string twice — the text;
//!   * `--arena` (`.temp/probe63/pm_arena2.txt`) prints `30` then the string's
//!     heap ADDRESS twice (`2571498759280`).
//! The second line is `AO-ARENA-GENERIC-PRINT-01` (filed as
//! `AO-ARENA-TEXT-PRINT-I64-01`): `convert.rs:292` rewrites
//! every `PrintStatement` into a `CallExpression` on the bare name `اطبع`, the
//! arena resolves that name through `ast_to_mir::get_c_runtime_name` (whose
//! sanitized table hard-wires `اطبع` to `print_i64`), and the type-dispatching
//! `-1` sentinel that the legacy `lower_print_statement` uses is never built. The
//! same freeze makes `اطبع(2.5)` print `1` where the default path prints
//! `2.500000` (`.temp/probe63/pd2.sha`). The cells below therefore assert the
//! ownership verdict and the MIR shape; the exit code only rules out a double
//! free.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::drop_elaboration::elaborate_drops;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction, Place, Projection, Terminator};
use shahin::normalizer::normalize_program;
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateReport, GateVerdict, OwnershipForward,
    OwnershipInput,
};
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;
use std::collections::HashMap;

struct Pipeline {
    /// Diagnostics from `OwnershipPass` — the source of the moved-field rules the
    /// analysis enforces before MIR even exists (AO-ARENA-FIELD-REINIT-01).
    analysis_errors: Vec<String>,
    /// Lowering diagnostics — fatal in production (`main.rs` exits before codegen).
    lower_errors: Vec<String>,
    /// AO-CAPABILITY-AT-LOWERING-01 (#88): the typed capability ledger behind the
    /// `AO-ARENA-*-GAP` entries of `lower_errors`. Read this, not the Arabic text.
    lower_gaps: Vec<shahin::arena_to_mir::LoweringGap>,
    /// Elaboration diagnostics — fatal in production since AO-DROP-ELAB-ARENA-01.
    elaboration_errors: Vec<String>,
    fns: Vec<MirFunction>,
    report: GateReport,
}

impl Pipeline {
    /// The production abort predicate: `main.rs:1233` exits on non-empty lowering
    /// diagnostics, `main.rs:1254` exits again before codegen even under
    /// `--force`, and the elaboration block added by AO-DROP-ELAB-ARENA-01 exits
    /// on any elaboration failure. An unsupported shape must hit one of these.
    fn abort_before_codegen(&self) -> bool {
        !self.lower_errors.is_empty() || !self.elaboration_errors.is_empty()
    }
}

/// The `--arena` pipeline exactly as `main.rs:1268-1660` runs it.
fn run(source: &str) -> Pipeline {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids.clone());
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    pass.run(&arena, root, symbol_strings.clone());
    let analysis_errors: Vec<String> = pass
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (mut fns, lower_errors) = a2m.generate_mir(&arena, &sema, root);
    let lower_gaps = a2m.lowering_gaps().to_vec();

    // main.rs:1291-1330 — layouts, elaboration, then the authoritative
    // schedule-commit point `S*`.
    let bool_type = sema.boolean_type();
    let mut elaboration_errors = Vec::new();
    for f in &mut fns {
        shahin::arena_to_mir::attach_struct_layouts_from_arena(f, &sema);
        elaboration_errors.extend(elaborate_drops(f, &sema, bool_type));
        f.commit_drop_schedule(bool_type);
    }

    let input = OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: Some(symbol_strings),
        node_type_ids: Some(node_type_ids),
        spans: None,
        canonical: Some(CanonicalBorrowTable {
            borrow_facts: sema.borrow_facts.clone(),
            borrow_fact_ids: sema.borrow_fact_ids.clone(),
        }),
        canonical_move: Some(CanonicalMoveTable {
            move_facts: sema.move_facts.clone(),
            move_fact_ids: sema.move_fact_ids.clone(),
            materialized: sema.move_facts_materialized,
        }),
    };
    let report = OwnershipForward::new(input).evaluate(&fns);
    Pipeline {
        analysis_errors,
        lower_errors,
        lower_gaps,
        elaboration_errors,
        fns,
        report,
    }
}

/// `متغير ن = س.العمر` — a projected read of a NUMBER field is a copy, not a
/// transfer; it must never have been affected by this track.
const SIBLING_COPY: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.العمر; اطبع(ن); ارجع 0 }"#;

/// The claim: move field `الاسم` out of `س`, then read the sibling `العمر`.
const PARTIAL_MOVE_THEN_SIBLING_READ: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; اطبع(س.العمر); اطبع(ن); ارجع 0 }"#;

/// A nested projection: `ن.داخلي.حقل`.
const NESTED_PROJECTION_MOVE: &str = r#"هيكل د { حقل: نص } هيكل م { داخلي: د }
دالة foo() -> عدد { متغير ن = م { داخلي: د { حقل: "ق" } }; متغير ط = ن.داخلي.حقل; ارجع 0 }"#;

/// The same path consumed by a RETURN instead of a binding (`ارجع ن.داخلي.حقل`).
/// There is no #32 temp carrier on that path — nothing binds the leaf's temp —
/// so the projected move still rules and the shape must stay refused (29-C §2:
/// the covering-destroy argument is preserved where it actually applies).
const NESTED_PROJECTION_RETURN: &str = r#"هيكل د { حقل: نص } هيكل م { داخلي: د }
دالة foo() -> نص { متغير ن = م { داخلي: د { حقل: "ق" } }; ارجع ن.داخلي.حقل }"#;

/// An element projection: `ع[0]`.
const ELEMENT_PROJECTION_MOVE: &str = r#"دالة foo() -> عدد { متغير ع = مصفوفة["ق", "ر"]; متغير ط = ع[0]; ارجع 0 }"#;

fn emitted_drops(mir: &[MirFunction]) -> Vec<Place> {
    let mut out = Vec::new();
    for f in mir {
        for b in &f.blocks {
            for instr in &b.instructions {
                if let Instruction::Drop(place, _) = instr {
                    out.push(place.clone());
                }
            }
        }
    }
    out
}

fn moved_places(mir: &[MirFunction]) -> Vec<Place> {
    let mut out = Vec::new();
    for f in mir {
        for r in &f.move_records {
            out.push(r.place.clone());
        }
        for b in &f.blocks {
            for instr in &b.instructions {
                if let Instruction::Assign(
                    _,
                    shahin::mir::Rvalue::Use(_, shahin::mir::Operand::Move(_, p)),
                ) = instr
                {
                    out.push(p.clone());
                }
            }
        }
    }
    out
}

fn validator_errors(mir: &[MirFunction]) -> Vec<shahin::mir_validator::MirValidationError> {
    shahin::mir_validator::validate_all_mir(mir)
        .into_iter()
        .flat_map(|(_, r)| r.errors)
        .collect()
}

/// The supported case: the pipeline accepts, and it accepts because the schedule
/// proves it — the move is recorded against the projected origin, and no whole-root
/// `Drop` of the partially moved local survives elaboration to cover it.
#[test]
fn partial_field_move_is_accepted_and_the_covering_destroy_is_elaborated_away() {
    let p = run(PARTIAL_MOVE_THEN_SIBLING_READ);
    assert!(
        p.lower_errors.is_empty(),
        "lowering rejected the partial move: {:?}",
        p.lower_errors
    );
    assert!(
        p.elaboration_errors.is_empty(),
        "drop elaboration failed: {:?}",
        p.elaboration_errors
    );
    assert_eq!(
        p.report.verdict,
        GateVerdict::Accept,
        "gate rejected/parked a sound partial move: {:?}",
        p.report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        validator_errors(&p.fns).is_empty(),
        "MIR validation failed on the elaborated body"
    );

    // The transfer resolved to the ORIGIN place (`س` + `[Field(i)]`), not to the
    // materialized temp — that is the carrier the record must carry, because it is
    // the path codegen nulls.
    let projected = moved_places(&p.fns)
        .into_iter()
        .filter(|p| !p.projection().is_empty())
        .collect::<Vec<_>>();
    assert!(
        projected.iter().any(|p| matches!(
            p,
            Place::Local {
                projection,
                ..
            } if projection.len() == 1 && matches!(projection[0], Projection::Field(0))
        )),
        "no move record against the projected origin: {projected:?}"
    );

    // And no covering destroy survived: every emitted `Drop` of the root local is
    // either projected (a residual field) or absent.
    let root = Place::local_only(0);
    let covering = emitted_drops(&p.fns)
        .into_iter()
        .filter(|place| *place == root)
        .collect::<Vec<_>>();
    assert!(
        covering.is_empty(),
        "a whole-root Drop of the partially moved local survived elaboration: {covering:?}"
    );
}

/// Reading a sibling is a copy, not a transfer: nothing about the schedule changes
/// and the root keeps its whole destroy. Control against over-rejection.
#[test]
fn copy_typed_sibling_read_keeps_the_whole_root_destroy() {
    let p = run(SIBLING_COPY);
    assert!(p.lower_errors.is_empty(), "{:?}", p.lower_errors);
    assert_eq!(
        p.report.verdict,
        GateVerdict::Accept,
        "gate rejected a plain field copy: {:?}",
        p.report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        moved_places(&p.fns)
            .iter()
            .all(|p| p.projection().is_empty()),
        "a copy of a number field must not record a projected move"
    );
}

/// The nested projection's LEAF is accepted by the temp carrier (29-C).
///
/// The old pin here required a rejection: the transfer resolved the origin as a
/// projection of the container (`ن` + `[Field(داخلي), Field(حقل)]`) and drop
/// elaboration, which tracks a partial move at the ROOT's field granularity,
/// left `ن.داخلي` `Init` so its destroy covered the moved cell (R2). That is
/// still true of the projected move — `ب.عنصر.س` (an element's field returned
/// by value) is refused where no temp carrier exists, pinned in
/// `arena_loop_scope_drop::nested_projected_owner_return_remains_fail_closed_on_both_paths`.
///
/// What changed is the DESTINATION shape: a binding consumes the read's own
/// anonymous result temp. `ن.داخلي` materialises `د` in temp 3, the leaf read
/// writes temp 4, and the binding takes temp 4 by `Move` — a temp this binder
/// solely owns, so no container cell is vacated and no root destroy is ever
/// left covering a moved one. Measured on `bea1db6d`+29-C:
///   * `Move(local4)` into the binding, `MirMoveRecord { place: local4, fact:
///     Some(FactId(1)) }` — the carrier record serves the Bind fact;
///   * drops: `د` (temp 3), the binding, and the container `ن`; the moved temp 4
///     keeps no drop;
///   * gate Accept, `false_copy=0`, `move_false_copy=0`, `drop_violation=0`,
///     `dblfree_violation=0`, `drop_gap=0`, and MIR validation clean.
/// The soundness argument is the #28/#32 contract: the read deep-copied the
/// leaf into temp 4, so the container's own copy is untouched. Re-measured
/// end to end (output `ق`, zero double frees) by the §6 probe before this
/// assertion was written.
#[test]
fn nested_leaf_bind_is_accepted_by_the_temp_carrier() {
    let p = run(NESTED_PROJECTION_MOVE);
    assert!(
        p.lower_errors.is_empty(),
        "the temp carrier must serve the nested leaf bind, got {:?}",
        p.lower_errors
    );
    assert!(
        p.elaboration_errors.is_empty(),
        "drop elaboration failed on the accepted shape: {:?}",
        p.elaboration_errors
    );
    assert!(
        p.lower_gaps.is_empty(),
        "an accepted shape must record no lowering gap, got {:?}",
        p.lower_gaps
    );
    assert_eq!(
        p.report.verdict,
        GateVerdict::Accept,
        "gate rejected a sound nested leaf bind: {:?}",
        p.report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(p.report.dblfree_violation_count, 0);
    assert_eq!(p.report.drop_violation_count, 0);
    assert_eq!(p.report.drop_gap_count, 0);
    assert!(
        validator_errors(&p.fns).is_empty(),
        "MIR validation failed on the elaborated body"
    );

    // The carrier moved the TEMP (no projection), and its record carries the
    // canonical Bind fact — that is what distinguishes this mechanism from the
    // projected move the root schedule cannot model.
    let carrier: Vec<_> = p
        .fns
        .iter()
        .flat_map(|f| f.move_records.iter())
        .filter(|r| r.place.projection().is_empty())
        .collect();
    assert!(
        carrier.iter().any(|r| r.fact.is_some()),
        "no fact-bearing move record on the carrier temp, got {:?}",
        p.fns
            .iter()
            .flat_map(|f| f.move_records.iter())
            .map(|r| (&r.place, r.fact))
            .collect::<Vec<_>>()
    );

    // The temp the carriage moved is not destroyed: exactly one owner survives.
    let moved_temp = carrier
        .iter()
        .map(|r| r.place.local())
        .find(|l| emitted_drops(&p.fns).iter().all(|d| d.local() != *l));
    assert!(
        moved_temp.is_some(),
        "the moved temp is still scheduled for drop: {:?}",
        emitted_drops(&p.fns)
    );
}

/// The element projection stays unsupported: the backend nulls `Field` paths
/// only (`mir_to_ir.rs:3501`), so an indexed cell cannot be vacated at the
/// transfer — and the carrier refuses it rather than shipping an aliased cell.
///
/// Measured channel: the Arena lowering rejects `ع[0]` as a source *before* the
/// ownership transfer is ever built (`AO-ARENA-INDEX`, `arena_to_mir.rs:6179`),
/// so the assertion accepts whichever rejection channel fires and then pins the
/// two facts that make it a rejection and not a silent gap:
///   * no `MirMoveRecord` is minted (the transfer never reaches ownership), and
///   * non-empty lowering diagnostics abort the build (`main.rs:1233`), and
///     still abort under `--force` (`main.rs:1254-1263` exits before codegen).
/// The gate verdict for this input is `Accept` — measured — because the gate
/// sees a module with no transfer at all; that is NOT evidence of support, which
/// is why the verdict is deliberately not asserted here.
#[test]
fn element_projection_move_is_still_rejected_at_the_transfer() {
    let p = run(ELEMENT_PROJECTION_MOVE);
    assert!(
        !p.lower_errors.is_empty(),
        "an element projection move must not compile, got lowers={:?}",
        p.lower_errors
    );
    assert!(
        p.lower_errors.iter().any(|e| e.contains("projection move")
            || e.contains("نقل من حقل")
            || e.contains("AO-ARENA-INDEX")),
        "expected a rejection from the projection-move carrier or the upstream \
         index channel, got {:?}",
        p.lower_errors
    );
    let minted: Vec<String> = p
        .fns
        .iter()
        .flat_map(|f| f.move_records.iter().map(|m| format!("{:?}", m.place)))
        .collect();
    assert!(
        minted.is_empty(),
        "a rejected element move must not mint a move record, got {:?}",
        minted
    );
    // The abort predicate `main.rs` applies to these diagnostics.
    assert!(
        p.abort_before_codegen(),
        "lowering diagnostics must be fatal before executable generation"
    );
}

/// The pass that makes the accepted case sound is a shared pass, not an arena
/// exception: a function with no partial move keeps the schedule it had, so the
/// wiring cannot silently re-drop or prune anything.
#[test]
fn a_body_without_a_partial_move_keeps_its_schedule() {
    let p = run(SIBLING_COPY);
    let drops = emitted_drops(&p.fns);
    assert!(
        !drops.is_empty(),
        "elaboration removed every destroy from a body that never moved a field"
    );
    // 1:1 with the committed schedule (OGA-DROP / INV-D-I-3).
    for f in &p.fns {
        let emitted: usize = f
            .blocks
            .iter()
            .map(|b| {
                b.instructions
                    .iter()
                    .filter(|i| matches!(i, Instruction::Drop(..)))
                    .count()
            })
            .sum();
        assert_eq!(
            emitted,
            f.drop_records.len(),
            "committed schedule and emitted drops diverged"
        );
        for (bi, b) in f.blocks.iter().enumerate() {
            for (ii, instr) in b.instructions.iter().enumerate() {
                if let Instruction::Drop(_, id) = instr {
                    let rec = &f.drop_records[*id];
                    assert_eq!(rec.location.block, bi, "drop id {id} re-anchored");
                    assert_eq!(rec.location.statement, ii, "drop id {id} re-anchored");
                }
            }
        }
        // Every block still terminates.
        for (bi, b) in f.blocks.iter().enumerate() {
            assert!(
                !matches!(b.terminator, Terminator::Unreachable) || b.instructions.is_empty(),
                "block {bi} lost its terminator"
            );
        }
    }
}

// ── AO-ARENA-FIELD-REINIT-01 ─────────────────────────────────────────────────
//
// The carrier (60.3) made a projected move *representable*; the analysis pass
// still refused every program that re-initialised the field it had moved out,
// because `OwnershipPass` kept the moved-field fact for the rest of the function
// (`src/ownership_pass.rs:1085` inserts it; the guards at `:1059`, `:1334`,
// `:1460`, `:1512` read it). A store to a place RE-INITIALISES that cell, so the
// fact has to die with the overwrite — the same rule the legacy snapshot already
// implements (WP-D D5: a whole-place re-init is lossless) and the same rule the
// gate asserts after elaboration.
//
// These cells drive the real pipeline, so they check the channel the CLI actually
// fails on: `OwnershipPass` diagnostics, not only the gate verdict.

/// `س.الاسم` moved out, then stored again.
const FIELD_MOVE_THEN_REASSIGN: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; س.الاسم = "بديل"; اطبع(س.الاسم); ارجع 0 }"#;

/// Same, but the whole variable is overwritten instead of the field.
const FIELD_MOVE_THEN_WHOLE_REASSIGN: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; س = شخص { الاسم: "جديد", العمر: 7 }; متغير ح = س.الاسم; اطبع(س.العمر); ارجع 0 }"#;

/// Re-initialising the moved field makes the whole holder usable again.
const FIELD_MOVE_REINIT_THEN_WHOLE_MOVE: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; س.الاسم = "بديل"; متغير ج = س; اطبع(ج.العمر); ارجع 0 }"#;

/// Negative control: the field is still moved out — nothing revived it.
const FIELD_MOVE_THEN_USE_WITHOUT_REINIT: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; متغير ح = س.الاسم; اطبع(ح); ارجع 0 }"#;

/// Negative control: writing a *different* field must not revive the moved one.
const FIELD_MOVE_THEN_STORE_OTHER_FIELD: &str = r#"هيكل شخص { الاسم: نص, العمر: عدد }
دالة main() -> عدد { متغير س = شخص { الاسم: "أحمد", العمر: 30 }; متغير ن = س.الاسم; س.العمر = 40; متغير ح = س.الاسم; اطبع(ح); ارجع 0 }"#;

fn moved_field_diagnostics(p: &Pipeline) -> Vec<String> {
    p.analysis_errors
        .iter()
        .filter(|m| m.contains("منقول") || m.contains("بعد نقل حقل"))
        .cloned()
        .collect()
}

/// The fix: a store to the moved-out cell clears exactly that moved fact, so the
/// re-initialised field is readable again and the pipeline reports nothing.
#[test]
fn reinitializing_a_moved_field_clears_its_moved_fact() {
    let p = run(FIELD_MOVE_THEN_REASSIGN);
    assert!(
        moved_field_diagnostics(&p).is_empty(),
        "a store that re-initialises the moved field must revive it, got {:?}",
        moved_field_diagnostics(&p)
    );
    assert!(
        p.lower_errors.is_empty() && p.elaboration_errors.is_empty(),
        "lowers={:?} elab={:?}",
        p.lower_errors,
        p.elaboration_errors
    );
    assert_eq!(
        p.report.verdict,
        GateVerdict::Accept,
        "gate rejected the re-init shape: {:?}",
        p.report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
}

/// A whole-variable assignment overwrites every field of the holder, so no field
/// of it can still be moved out.
#[test]
fn reassigning_the_whole_variable_clears_every_moved_field() {
    let p = run(FIELD_MOVE_THEN_WHOLE_REASSIGN);
    assert!(
        moved_field_diagnostics(&p).is_empty(),
        "the whole-variable store must reset the moved-field state, got {:?}",
        moved_field_diagnostics(&p)
    );
    assert!(p.lower_errors.is_empty(), "{:?}", p.lower_errors);
}

/// Consequence the WP-D matrix already grades as sound: once the field is
/// re-initialised, the holder is whole again and may move as a unit.
#[test]
fn the_holder_is_whole_again_after_the_field_is_reinitialized() {
    let p = run(FIELD_MOVE_REINIT_THEN_WHOLE_MOVE);
    assert!(
        moved_field_diagnostics(&p).is_empty(),
        "moving the whole holder after re-initialising its field is legal, got {:?}",
        moved_field_diagnostics(&p)
    );
    assert!(p.lower_errors.is_empty(), "{:?}", p.lower_errors);
    assert_eq!(
        p.report.verdict,
        GateVerdict::Accept,
        "gate rejected a re-initialized whole move: {:?}",
        p.report
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    );
}

/// The fix must not become a blanket: without a store, the second read of the
/// moved field is still a use-after-move, and the pass still says so.
#[test]
fn using_a_moved_field_without_reinitializing_is_still_refused() {
    let p = run(FIELD_MOVE_THEN_USE_WITHOUT_REINIT);
    assert!(
        !moved_field_diagnostics(&p).is_empty(),
        "the moved-field guard was lost: the second read must still be refused \
         (analysis={:?}, lowers={:?})",
        p.analysis_errors,
        p.lower_errors
    );
}

/// Nor may a store to a *sibling* field revive the moved cell: the clear is
/// keyed to exactly the place that was written.
#[test]
fn storing_a_sibling_field_does_not_revive_the_moved_one() {
    let p = run(FIELD_MOVE_THEN_STORE_OTHER_FIELD);
    assert!(
        !moved_field_diagnostics(&p).is_empty(),
        "a store to العمر must not clear the moved fact for الاسم, got {:?}",
        p.analysis_errors
    );
}

// ── AO-CAPABILITY-AT-LOWERING-01 (#88) ─────────────────────────────────
//
// The refusal a MIR producer makes is *about the producer*. Until #88 the three
// projected-move sites said `غير مدعوم في نموذج الملكية الحالي` — an
// ownership-model claim emitted by lowering, keyed on a node id, with no stable
// code and no position. The user therefore read a limitation of one component as
// a safety ruling by another component that had not been asked. The cells below
// pin the reclassification: a gap is tagged, says "فجوة قدرة", and never claims
// the ownership model; the safety ruling for the supported shape still comes
// from the model (a real `MirMoveRecord`, graded by the gate).

/// The nested path consumed by a RETURN stays refused, with its reason.
///
/// This is the shape that keeps the R2 argument alive: `ارجع ن.داخلي.حقل` has
/// no binding to consume the leaf's temp, so the carrier declines, the transfer
/// still resolves the origin as `ن` + `[Field, Field]` and the depth guard fires
/// — the intermediate field's destroy would cover the moved cell. Restating the
/// binding cell must not soften this one, so it is pinned here explicitly (the
/// CLI-level twin is `arena_loop_scope_drop`).
#[test]
fn nested_projection_return_is_still_refused_at_the_transfer() {
    use shahin::arena_to_mir::LoweringGap;
    let p = run(NESTED_PROJECTION_RETURN);
    assert!(
        !p.lower_errors.is_empty(),
        "a nested projection move consumed by a return must not compile"
    );
    assert!(
        p.lower_gaps.contains(&LoweringGap::NestedProjectionDepth)
            || p.lower_gaps.contains(&LoweringGap::UnresolvedMoveOrigin),
        "the depth/origin guard must be the one refusing it, got {:?}",
        p.lower_gaps
    );
    assert!(
        p.abort_before_codegen(),
        "the refused shape must stop the build"
    );
}

/// The depth limit no longer fires for the binding shape, and the stop is gone.
///
/// The old pin required `LoweringGap::NestedProjectionDepth`, a tag and
/// `abort_before_codegen()`. The carrier consumes the leaf's temp before any
/// transfer resolution, so the depth guard (`consuming_transfer`) is never
/// reached for this host; the gap ledger stays empty and the build proceeds.
/// The rest of the old pin is KEPT and made checkable: lowering still never
/// words any diagnostic as an ownership-model verdict — asserted here and,
/// for every shape in this file, by
/// `lowering_never_words_a_refusal_as_an_ownership_verdict`.
#[test]
fn nested_leaf_bind_records_no_depth_gap() {
    use shahin::arena_to_mir::LoweringGap;
    let p = run(NESTED_PROJECTION_MOVE);
    assert!(
        !p.lower_gaps.contains(&LoweringGap::NestedProjectionDepth),
        "the temp carrier must precede the depth guard, got {:?}",
        p.lower_gaps
    );
    assert!(
        !p.lower_gaps
            .contains(&LoweringGap::ProjectedMoveShape),
        "the accepted shape must not be classified as a projected move, got {:?}",
        p.lower_gaps
    );
    assert!(
        p.lower_errors.is_empty(),
        "no lowering diagnostic expected, got {:?}",
        p.lower_errors
    );
    assert!(
        !p.abort_before_codegen(),
        "the accepted shape must not stop the build: {:?}",
        p.lower_errors
    );
    let text = p.lower_errors.join("\n");
    assert!(
        !text.contains("نموذج الملكية"),
        "lowering must not claim an ownership-model verdict, got {:?}",
        p.lower_errors
    );
}

/// Guard over every shape this file drives: no lowering diagnostic may be worded
/// as an ownership ruling, and every recorded gap must be findable by its own
/// ASCII tag (so no surface has to match Arabic to classify it).
#[test]
fn lowering_never_words_a_refusal_as_an_ownership_verdict() {
    use shahin::arena_to_mir::LoweringGap;
    for src in [
        SIBLING_COPY,
        PARTIAL_MOVE_THEN_SIBLING_READ,
        NESTED_PROJECTION_MOVE,
        NESTED_PROJECTION_RETURN,
        ELEMENT_PROJECTION_MOVE,
    ] {
        let p = run(src);
        for e in &p.lower_errors {
            assert!(
                !e.contains("نموذج الملكية"),
                "lowering emitted an ownership-model claim for {:?}: {}",
                src,
                e
            );
        }
        for g in &p.lower_gaps {
            assert!(
                p.lower_errors.iter().any(|e| e.contains(g.tag())),
                "gap {:?} was recorded without its tag in the diagnostics, got {:?}",
                g,
                p.lower_errors
            );
        }
    }
}

/// The shape the model DOES support must be free of gaps, and its transfer must
/// reach MIR as a move record — the evidence the terminal authority grades. That
/// is the division of labour #88 protects: lowering emits, ownership rules.
#[test]
fn the_supported_partial_move_is_gap_free_and_still_mints_evidence() {
    let p = run(PARTIAL_MOVE_THEN_SIBLING_READ);
    assert!(
        p.lower_gaps.is_empty(),
        "a depth-1 projected move is supported; it must not record a gap, got {:?}",
        p.lower_gaps
    );
    assert!(
        p.lower_errors.is_empty(),
        "supported shape produced lowering diagnostics: {:?}",
        p.lower_errors
    );
    let minted: usize = p.fns.iter().map(|f| f.move_records.len()).sum();
    assert!(
        minted > 0,
        "the transfer must exist as MIR evidence for the ownership authority"
    );
    let projected = moved_places(&p.fns)
        .iter()
        .any(|place| !place.projection().is_empty());
    assert!(
        projected,
        "the move record must keep the projected place, got {:?}",
        moved_places(&p.fns)
    );
}

/// Which component refuses the element shape, measured rather than assumed.
/// `ع[0]` is stopped by the index channel (`AO-ARENA-INDEX`) before any
/// consuming transfer is built, so the projected-move gap ledger must stay
/// empty for it: the carrier never sees an element source on this route. (On the
/// CLI the same program stops even earlier — `مصفوفة[..]` is not SHAHIN syntax,
/// and the parser gate refuses the recovered AST with `E10001`.)
#[test]
fn the_element_shape_is_refused_upstream_not_by_the_move_carrier() {
    use shahin::arena_to_mir::LoweringGap;
    let p = run(ELEMENT_PROJECTION_MOVE);
    assert!(
        p.abort_before_codegen(),
        "the element shape must still stop the build, got lowers={:?}",
        p.lower_errors
    );
    assert!(
        p.lower_errors
            .iter()
            .any(|e| e.contains("AO-ARENA-INDEX") || e.contains("AO-ARENA-ARRAY-LITERAL")),
        "expected the upstream index/array channel to refuse it, got {:?}",
        p.lower_errors
    );
    assert!(
        !p.lower_gaps
            .iter()
            .any(|g| matches!(g, LoweringGap::ProjectedMoveShape)
                || matches!(g, LoweringGap::NestedProjectionDepth)),
        "the move carrier must not be the one refusing the element shape, got {:?}",
        p.lower_gaps
    );
    let minted: usize = p.fns.iter().map(|f| f.move_records.len()).sum();
    assert_eq!(
        minted, 0,
        "a refused element move must not mint a move record"
    );
}
