//! B1 reachability probe (read-only instrument).
//!
//! Question (AO-DROP-B1-CARRIER-REACHABILITY-01 U1): can the SHIPPING AST
//! carrier emit an *unconditional* `Drop` at a point that is reachable on an
//! execution path where the dropped local was NEVER initialized?
//!
//! Why that question is the whole question: the shipping (AST) carrier never
//! creates drop flags (`get_or_create_drop_flag` has no production caller), so
//! every `Drop` whose style resolves to `Conditional` is emitted UNGUARDED; and
//! the entry zero-init of owned slots is compiled out for that carrier
//! (`typed_locals_count == 0` in `mir_to_ir.rs`). Therefore an emitted `Drop`
//! that is reachable without any prior initialisation of its place compiles to
//! `free(<indeterminate alloca contents>)`.
//!
//! This probe performs an exact existential reachability check per drop site:
//! delete every whole-local initialisation of the dropped local from the
//! position graph and ask whether the drop site is still reachable from entry.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, MirFunction};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;
use std::collections::HashSet;

fn lower(source: &str) -> Vec<MirFunction> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    analyzer.analyze(&program);
    assert!(
        analyzer.errors().is_empty(),
        "semantic errors: {:?}",
        analyzer
            .errors()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );

    let mut arena = shahin::semantic_arena::SemanticArena::new();
    let programs = [&program];
    let (funcs, _diag) = generate_mir_from_program(
        &programs[..],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut arena,
    );
    funcs
}

/// True when `instr` (re)initialises the WHOLE storage of `local`.
fn initialises(instr: &Instruction, local: usize) -> bool {
    match instr {
        Instruction::Assign(place, _) => place.is_simple() && place.local() == local,
        _ => false,
    }
}

/// Is the position `(goal_block, goal_stmt)` reachable from entry on a path
/// that never executes a whole-local initialisation of `local`?
fn reachable_without_init(
    f: &MirFunction,
    local: usize,
    goal_block: usize,
    goal_stmt: usize,
) -> bool {
    let n = f.blocks.len();
    if f.entry >= n || goal_block >= n {
        return false;
    }
    let cfg = f.build_cfg();
    // Position = (block, idx) where idx in 0..=block.instructions.len().
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut stack: Vec<(usize, usize)> = vec![(f.entry, 0)];
    while let Some((b, i)) = stack.pop() {
        if !seen.insert((b, i)) {
            continue;
        }
        if b == goal_block && i == goal_stmt {
            return true;
        }
        let block = &f.blocks[b];
        let len = block.instructions.len();
        // Walk forward through the block, stopping the walk at the first
        // initialisation of `local` (that path is no longer "uninitialised").
        let mut j = i;
        let mut blocked = false;
        while j < len {
            if initialises(&block.instructions[j], local) {
                blocked = true;
                break;
            }
            j += 1;
        }
        if blocked {
            // Positions strictly between i and the initialisation are reachable
            // without init; the initialisation itself and beyond are not.
            for k in i..j {
                if !seen.contains(&(b, k)) {
                    stack.push((b, k));
                }
            }
            // Also allow "arriving at the initialisation position" as a target.
            if b == goal_block && goal_stmt == j {
                return true;
            }
            continue;
        }
        for k in i..len {
            if !seen.contains(&(b, k)) {
                stack.push((b, k));
            }
        }
        // Fall through to the terminator.
        if b == goal_block && goal_stmt == len {
            return true;
        }
        // A Call's destination initialises its place at the terminator.
        if let shahin::mir::Terminator::Call {
            destination: Some((place, _)),
            ..
        } = &block.terminator
        {
            if place.is_simple() && place.local() == local {
                continue;
            }
        }
        for &s in cfg.successors(b) {
            if s < n {
                stack.push((s, 0));
            }
        }
    }
    false
}

struct Finding {
    func: String,
    local: usize,
    name: String,
    ty: String,
    block: usize,
    stmt: usize,
}

fn scan(f: &MirFunction, out: &mut Vec<Finding>) {
    for b in &f.blocks {
        for (k, instr) in b.instructions.iter().enumerate() {
            if let Instruction::Drop(place, _) = instr {
                if !place.is_simple() {
                    continue;
                }
                let local = place.local();
                if reachable_without_init(f, local, b.id, k) {
                    out.push(Finding {
                        func: f.name.clone().unwrap_or_default(),
                        local,
                        name: f
                            .locals
                            .get(local)
                            .and_then(|l| l.name.clone())
                            .unwrap_or_else(|| "<anon>".into()),
                        ty: format!("{:?}", f.locals.get(local).map(|l| l.ty)),
                        block: b.id,
                        stmt: k,
                    });
                }
            }
        }
    }
}

/// Shapes that MUST NOT reach an unguarded drop on a never-initialised path.
///
/// Scope note: this instrument asks "is a drop reachable with **no**
/// initialisation of its place?". It is the right question for the B1/D2 class and
/// the wrong one for the D1 class (`INV-HOIST-DROP`), where the place *is*
/// initialised once and the harm is a destruction per iteration. `p5_while_body`
/// is listed here as an invariant guard only; it stays clean both before and after
/// the D1 fix, and D1's discriminating cells are the `d1_*` CLI cells plus the
/// `mir_optimize` unit test.
const CLEAN: &[(&str, &str)] = &[
    (
        "p1_unconditional",
        "دالة foo() {\n    متغير س = \"أ\"\n    اطبع_نص(س)\n}\n",
    ),
    (
        "p2_decl_inside_if",
        "دالة foo(ش: منطقي) {\n    اذا (ش) {\n        متغير س = \"أ\"\n        اطبع_نص(س)\n    }\n}\n",
    ),
    (
        "p5_while_body",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"أ\"\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n}\n",
    ),
    (
        "p14_while_return",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"أ\"\n        اذا (ش) { ارجع }\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n}\n",
    ),
    (
        "p17_nested_while",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        طالما (ع < 2) {\n            متغير س = \"أ\"\n            اطبع_نص(س)\n        }\n        ع = ع + 1\n    }\n}\n",
    ),
    (
        "p18_while_struct",
        "هيكل م { حقل: نص }\nدالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير ن = م { حقل: \"أ\" }\n        اطبع_نص(ن.حقل)\n        ع = ع + 1\n    }\n}\n",
    ),
];

/// Shapes that still reach an unguarded drop on a never-initialised path: the
/// OPEN `D2` defect (`break` / `continue` scope-exit scheduling). Measured and
/// printed, never asserted away -- closing `D2` empties this list.
const CLEAN_D2_SHAPES: &[(&str, &str)] = &[
    (
        "p12_while_break",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"أ\"\n        اذا (ش) { اكسر }\n        اطبع_نص(س)\n    }\n}\n",
    ),
    (
        "p13_while_continue",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"أ\"\n        اذا (ش) { أكمل }\n        اطبع_نص(س)\n        ع = ع + 1\n    }\n}\n",
    ),
    (
        "p15_for_break",
        "دالة foo(ش: منطقي) {\n    لكل i من 0 الى 2 {\n        متغير س = \"أ\"\n        اذا (ش) { اكسر }\n        اطبع_نص(س)\n    }\n}\n",
    ),
    (
        "p16_while_break_after_decl_only",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير س = \"أ\"\n        اذا (ش) { اكسر }\n    }\n    اطبع_نص(\"بعد\")\n}\n",
    ),
    (
        "p19_while_array_break",
        "دالة foo(ش: منطقي) {\n    متغير ع = 0\n    طالما (ع < 3) {\n        متغير م = [1, 2]\n        اذا (ش) { اكسر }\n        اطبع(م)\n    }\n}\n",
    ),
];

fn findings_for(src: &str) -> Vec<Finding> {
    let funcs = lower(src);
    let mut findings = Vec::new();
    for f in &funcs {
        scan(f, &mut findings);
    }
    findings
}

/// The invariant: on the `CLEAN` shapes no `Drop` is reachable from entry on a
/// path that never initialises its place. Because the shipping (AST) carrier
/// emits `Conditional` drops unguarded and compiles the entry zero-init out
/// (`typed_locals_count == 0`), such a `Drop` would compile to a free of
/// indeterminate storage.
#[test]
fn clean_shapes_have_no_never_initialised_drop() {
    for (label, src) in CLEAN {
        let findings = findings_for(src);
        assert!(
            findings.is_empty(),
            "{label}: {} drop site(s) reachable without initialisation: {:?}",
            findings.len(),
            findings
                .iter()
                .map(|f| format!(
                    "{} local={} ({}) blk{} stmt{}",
                    f.func, f.local, f.name, f.block, f.stmt
                ))
                .collect::<Vec<_>>()
        );
    }
}

/// The `break` / `continue` shapes that used to be the `D2` witnesses. `D2-C` (the
/// scoped enclosing sweep + the `scope_dropped` exclusion in
/// `drop_all_active_locals`) removed them, so they are now part of the invariant:
/// no `Drop` may be reachable on a path that never initialised its place.
#[test]
fn d2_shapes_have_no_never_initialised_drop() {
    for (label, src) in CLEAN_D2_SHAPES {
        let findings = findings_for(src);
        assert!(
            findings.is_empty(),
            "{label}: {} drop site(s) reachable without initialisation: {:?}",
            findings.len(),
            findings
                .iter()
                .map(|f| format!(
                    "{} local={} ({}) blk{} stmt{}",
                    f.func, f.local, f.name, f.block, f.stmt
                ))
                .collect::<Vec<_>>()
        );
    }
}
