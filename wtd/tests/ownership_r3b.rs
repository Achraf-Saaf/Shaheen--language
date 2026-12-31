//! R3-B gate tests (B.2 borrow registration + B.3 access checking).
//!
//! RFC: docs/compiler/r3-b-access-borrow-state-machine.md — §6.
//! T1..T6  (B.2): borrow registration on real `Place` values.
//! T7..T16 (B.3): access checking via `check_access` / `kill_borrows_on_access`.
//!   (T16/P6 was moved up from B.4 into the B.3 gate; since B.4.3 the legacy F8
//!   kill-at-first-use path is gone and it is satisfied by NLL last-use liveness.)
//! T11/T15/T16 use REAL source spans (R3-B.4 NLL last-use liveness): T11/P6 and
//! T16/P6 reborrow-after-last-use are valid, T15/P8 (old holder after reborrow)
//! errors — T15 was deferred to B.4 per RFC §5 R3-B.3 and is re-enabled here.
//! T10 uses real spans too: the write `س = 5` while the borrow is still live is
//! invalid (NLL `can_mutate_variable` reports the live borrow).
//!
//! T1..T6 exercise B.2 (borrow registration on real `Place` values); T9 and
//! T12 are the B.3 access-pipeline tests that were RED before the pipeline.

use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let parse_errors = parser.errors().clone();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    if !parse_errors.is_empty() {
        pass.ctx.valid = false;
    }
    pass
}

fn foo_with_fields<'a>(statements: &'a str) -> String {
    format!(
        "دالة foo() {{\n    هيكل صف {{ أ: عدد, ب: عدد }}\n    متغير كائن = صف {{ أ: 1, ب: 2 }};\n{}\n}}",
        statements
    )
}

fn foo_with_scalar<'a>(statements: &'a str) -> String {
    format!("دالة foo() {{\n    متغير س = 5;\n{}\n}}", statements)
}

// ============================================================================
// T1..T6 — Borrow registration on fields (RFC §6 المرحلة B.2)
// ============================================================================

#[test]
fn r3b_t1_mut_borrow_same_field_twice_conflicts() {
    // &متحرك كائن.أ twice → BorrowConflict
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن.أ;");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T1: two &mut borrows of the same field must conflict"
    );
}

#[test]
fn r3b_t2_mut_borrow_disjoint_fields_allowed() {
    // &متحرك كائن.أ then &متحرك كائن.ب → valid (disjoint fields)
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن.ب;");
    let pass = run_ownership_pass(&source);
    assert!(pass.valid(), "T2: &mut of disjoint fields must be valid");
}

#[test]
fn r3b_t3_borrow_struct_while_field_borrowed_conflicts() {
    // &متحرك كائن.أ then &متحرك كائن → BorrowConflict
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن;");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T3: &mut whole struct while a field is borrowed must conflict"
    );
}

#[test]
fn r3b_t4_borrow_field_while_struct_borrowed_conflicts() {
    // &متحرك كائن then &متحرك كائن.أ → BorrowConflict
    let source = foo_with_fields("    متغير م1 = &متحرك كائن;\n    متغير م2 = &متحرك كائن.أ;");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T4: &mut of a field while the whole struct is borrowed must conflict"
    );
}

#[test]
fn r3b_t5_shared_borrow_same_field_twice_allowed() {
    // &كائن.أ then &كائن.أ → valid (shared + shared)
    let source = foo_with_fields("    متغير م1 = &كائن.أ;\n    متغير م2 = &كائن.أ;");
    let pass = run_ownership_pass(&source);
    assert!(
        pass.valid(),
        "T5: two shared borrows of the same field must be valid"
    );
}

#[test]
fn r3b_t6_mut_then_shared_borrow_field_conflicts() {
    // &متحرك كائن.أ then &كائن.أ → BorrowConflict
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &كائن.أ;");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T6: shared borrow after &mut of the same field must conflict"
    );
}

// ============================================================================
// T7..T16 — Access checking (RFC §6 المرحلة B.3)
// ============================================================================

#[test]
fn r3b_t7_write_root_while_field_borrowed_errors() {
    // P5: `كائن = صف{..}` while `&متحرك كائن.أ` is live → error
    let source = foo_with_fields("    متغير ر = &متحرك كائن.أ;\n    كائن = صف { أ: 3, ب: 4 };");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T7 (P5): writing the whole struct while a field is borrowed must error"
    );
}

#[test]
fn r3b_t8_write_disjoint_field_while_field_borrowed_valid() {
    // P4: `كائن.ب = 5` while `&متحرك كائن.أ` is live → valid (disjoint)
    let source = foo_with_fields("    متغير ر = &متحرك كائن.أ;\n    كائن.ب = 99;");
    let pass = run_ownership_pass(&source);
    assert!(
        pass.valid(),
        "T8 (P4): writing a disjoint field while another field is borrowed must be valid"
    );
}

#[test]
fn r3b_t9_write_same_field_while_field_borrowed_errors() {
    // `كائن.أ = 5` while `&متحرك كائن.أ` is live → error
    let source = foo_with_fields("    متغير ر = &متحرك كائن.أ;\n    كائن.أ = 5;");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T9: writing the borrowed field itself must error"
    );
    assert!(
        pass.diagnostics()
            .iter()
            .any(|d| d.message.contains("MutateWhileBorrowed")),
        "T9: the write must be reported via check_access (MutateWhileBorrowed)"
    );
}

#[test]
fn r3b_t10_write_after_borrow_then_deref_errors() {
    // `&متحرك س` then `س = 5` then `اطبع *ص` → error (borrow still live)
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    س = 5;\n    اطبع(*ص);");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T10: writing while the mutable borrow is still live (used later) must error"
    );
}

#[test]
fn r3b_t11_two_prints_then_write_valid() {
    // `&متحرك س`; `اطبع ص`; `اطبع ص`; `س = 5` → valid (borrow ends at last use)
    // R3-B.4: needs REAL spans — the write must be provably AFTER the holder's
    // last use (dummy (0,0) locations cannot express that ordering).
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    اطبع(ص);\n    اطبع(ص);\n    س = 5;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T11: writing after the borrow's last use must be valid"
    );
}

#[test]
fn r3b_t12_read_while_mut_borrowed_errors() {
    // P2: `اطبع س` while `&متحرك س` is live → error
    let source = foo_with_scalar("    متغير ب = &متحرك س;\n    اطبع(س);");
    let pass = run_ownership_pass(&source);
    assert!(
        !pass.valid(),
        "T12 (P2): reading while a mutable borrow is live must error"
    );
    assert!(
        pass.diagnostics()
            .iter()
            .any(|d| d.message.contains("UseWhileBorrowed")),
        "T12: the read must be reported via check_access (UseWhileBorrowed)"
    );
}

#[test]
fn r3b_t13_deref_after_mut_borrow_valid() {
    // `&متحرك س` then `اطبع *ص` → valid (reading through the reference)
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    اطبع(*ص);");
    let pass = run_ownership_pass(&source);
    assert!(
        pass.valid(),
        "T13: dereferencing the mutable reference must be valid"
    );
}

#[test]
fn r3b_t14_read_while_shared_borrowed_valid() {
    // `&س` then `اطبع س` → valid (shared read is allowed)
    let source = foo_with_scalar("    متغير ب = &س;\n    اطبع(س);");
    let pass = run_ownership_pass(&source);
    assert!(
        pass.valid(),
        "T14: reading while a shared borrow is live must be valid"
    );
}

#[test]
fn r3b_t15_use_old_holder_after_reborrow_walk_is_forward_only() {
    // P8: `&متحرك س`; `اطبع *ب`; `&متحرك س`; `اطبع *ب`.
    // DECISION B1 (E1): this cell used to require the WALK to reject the stale
    // holder use. #124 established that the rule it was asking for (a backward
    // "is my borrow still live past a second borrow?" question) cannot be
    // answered by the forward walk; it was removed on purpose. The safety
    // property is pinned end-to-end instead — both routes refuse this program
    // (legacy E30002 conflict at the reborrow; arena MIR NLL "double &mut"):
    // see tests/e1_dead_holder_terminal_rejection.rs and
    // docs/compiler/AO-E1-DEAD-HOLDER-RULE-GAP.md.
    let source = foo_with_scalar(
        "    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب);",
    );
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T15 (P8): the forward walk is documented to ACCEPT this shape — the \
         dead-holder rule is absent by decision (#124). If this goes red, a \
         liveness pass landed: restate this cell deliberately and update \
         AO-E1-DEAD-HOLDER-RULE-GAP.md rather than reverting"
    );
}

#[test]
fn r3b_t16_reborrow_after_last_use_valid() {
    // P6: `&متحرك س`; `اطبع *ب`; `&متحرك س` → valid (first borrow dead at reborrow)
    // R3-B.4: needs REAL spans — the reborrow must be provably AFTER the
    // holder's last use.
    let source =
        foo_with_scalar("    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T16 (P6): reborrowing after the holder's last use must be valid"
    );
}

// ============================================================================
// R3-B.4 span-pipeline verification — parser → normalizer → convert must
// preserve real line/column into the arena SpanTable when a SourceManager-backed
// SourceSpanResolver is supplied via convert_program_with_resolver.
// ============================================================================

use shahin::ast_arena::{get_node_span, Node};
use shahin::convert::{convert_program_with_resolver, SourceSpanResolver};
use shahin::intern::{Arena, NodeId, SpanTable};
use shahin::source_manager::{SourceManager, SourceSpan};

struct ManagerResolver<'a> {
    sm: &'a SourceManager,
}

impl SourceSpanResolver for ManagerResolver<'_> {
    fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
        let file = self.sm.get(span.file)?;
        let sl = file.line_col(span.start)?;
        let el = file.line_col(span.end).unwrap_or(sl);
        Some((
            sl.line as usize,
            sl.column as usize,
            el.line as usize,
            el.column as usize,
        ))
    }
}

#[allow(dead_code)]
struct ConvertedWithSpans {
    arena: Arena<Node>,
    root: NodeId,
    spans: SpanTable,
    pool: InternPool,
}

fn convert_with_real_spans(source: &str) -> ConvertedWithSpans {
    let id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        id,
        std::path::PathBuf::from("r3b_span.sha"),
        source.to_string(),
    );

    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, id);
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = {
        let resolver = ManagerResolver { sm: &sm };
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &resolver)
    };
    ConvertedWithSpans {
        arena,
        root,
        spans,
        pool,
    }
}

fn node_lines(c: &ConvertedWithSpans, is_target: impl Fn(&Node) -> bool) -> Vec<usize> {
    let mut lines: Vec<usize> = c
        .arena
        .iter()
        .filter(|(_, node)| is_target(node))
        .map(|(_, node)| c.spans.get(get_node_span(node)).start_line)
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn r3b_b4_real_spans_survive_parser_normalizer_convert() {
    let source = concat!(
        "دالة foo() {\n",
        "هيكل صف { أ: عدد, ب: عدد }\n",
        "متغير كائن = صف { أ: 1, ب: 2 };\n",
        "متغير م1 = &متحرك كائن.أ;\n",
        "متغير م2 = &متحرك كائن;\n",
        "اطبع(كائن.ب);\n",
        "متغير مصف = [10, 20, 30];\n",
        "متغير ع = مصف[1];\n",
        "متغير ص = &متحرك مصف[0];\n",
        "متغير ب = &متحرك س;\n",
        "اطبع(*ب);\n",
        "كائن.أ = 5;\n",
        "}",
    );
    let c = convert_with_real_spans(source);

    // ReferenceExpression `&متحرك ...` → lines 4, 5, 9, 10.
    let mut ref_lines = node_lines(&c, |n| matches!(n, Node::ReferenceExpression { .. }));
    ref_lines.sort_unstable();
    assert_eq!(
        ref_lines,
        vec![4, 5, 9, 10],
        "ReferenceExpression spans must be real and land on the exact lines"
    );

    // FieldAccess `كائن.أ` / `كائن.ب` → lines 4, 6, 12.
    let mut fa_lines = node_lines(&c, |n| matches!(n, Node::FieldAccess { .. }));
    fa_lines.sort_unstable();
    assert_eq!(fa_lines, vec![4, 6, 12], "FieldAccess spans must be real");

    // IndexExpression `مصف[1]` / `مصف[0]` → lines 8, 9.
    let mut idx_lines = node_lines(&c, |n| matches!(n, Node::IndexExpression { .. }));
    idx_lines.sort_unstable();
    assert_eq!(idx_lines, vec![8, 9], "IndexExpression spans must be real");

    // Dereference `*ب` is parsed as PrefixExpression("*") → line 11.
    let mut deref_lines = node_lines(
        &c,
        |n| matches!(n, Node::PrefixExpression { operator, .. } if c.pool.get(*operator) == "*"),
    );
    deref_lines.sort_unstable();
    assert_eq!(deref_lines, vec![11], "deref (*) spans must be real");

    // Every Identifier must carry a non-dummy span.
    for (id, node) in c.arena.iter() {
        if matches!(node, Node::Identifier { .. }) {
            let span = c.spans.get(get_node_span(node));
            assert!(
                span.start_line >= 1,
                "Identifier node {:?} must have a real span, got start_line {}",
                id,
                span.start_line
            );
        }
    }

    // Statement nodes (var + expression statements) must carry real spans too.
    for (id, node) in c.arena.iter() {
        if matches!(
            node,
            Node::LetStatement { .. } | Node::ExpressionStatement { .. }
        ) {
            let span = c.spans.get(get_node_span(node));
            assert!(
                span.start_line >= 1,
                "statement node {:?} must have a real span, got start_line {}",
                id,
                span.start_line
            );
        }
    }
}

// ============================================================================
// R3-B.4 pipeline verification — real arena spans must flow through
// OwnershipPass::loc_for into the engine's NLL last-use locations.
// ============================================================================

fn run_ownership_pass_with_spans(
    source: &str,
) -> (OwnershipPass, Arena<Node>, SpanTable, InternPool) {
    let id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        id,
        std::path::PathBuf::from("r3b_b41.sha"),
        source.to_string(),
    );

    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, id);
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = {
        let resolver = ManagerResolver { sm: &sm };
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &resolver)
    };

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    pool = sema.take_pool();

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .node_type_ids
        .iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    pass.set_spans(spans.clone());

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    (pass, arena, spans, pool)
}

#[test]
fn r3b_b41_real_locations_flow_into_pass_engine() {
    // `س` is declared at TOP-LEVEL scope (never exited, so the engine's
    // last-use record survives the pass) and used once at the read `س + 1`
    // on line 3. Its recorded last-use Location must be REAL when the pass
    // is wired with real spans.
    let source = concat!(
        "متغير س = 5;\n",
        "دالة foo() {\n",
        "متغير ص = س + 1;\n",
        "اطبع(ص);\n",
        "}",
    );

    let (pass, arena, _spans, pool) = run_ownership_pass_with_spans(source);
    let decl_s = arena
        .iter()
        .find(|(_, node)| {
            matches!(node, Node::LetStatement { name, .. } if pool.get(*name).to_string() == "س")
        })
        .map(|(id, _)| id)
        .expect("declaration of `س`");
    let var_id = pass
        .ctx
        .lookup_variable(decl_s)
        .expect("`س` must be registered in the pass context");
    let last_use = pass
        .ctx
        .last_use_of(var_id)
        .expect("`س` is used at `س + 1`, so it must have a recorded last use");
    assert!(
        last_use.line >= 1,
        "B.4.1: last-use must carry a real line, got {:?}",
        last_use
    );

    // Contrast: the plain harness (no set_spans) has no real position to record. It
    // does NOT get `Location::dummy()` verbatim: `OwnershipContext::stamp` recognises
    // the untouched (0,0,seq 0) sentinel and replaces the sequence with the walk's own
    // `visit_seq`, precisely so two accesses at an unstamped position stay
    // distinguishable to NLL liveness. So the assertion is about the POSITION staying
    // dummy while `seq` carries the stamp — which is what B.4.1 documents.
    let pass_dummy = run_ownership_pass(source);
    let var_dummy = pass_dummy
        .ctx
        .lookup_variable(decl_s)
        .expect("`س` must be registered in the dummy pass context");
    let last_use_dummy = pass_dummy
        .ctx
        .last_use_of(var_dummy)
        .expect("`س` must have a recorded last use even with dummy spans");
    assert_eq!(
        (last_use_dummy.line, last_use_dummy.column),
        (
            shahin::ownership::Location::dummy().line,
            shahin::ownership::Location::dummy().column,
        ),
        "B.4.1: without spans the position must stay the dummy (0, 0), got {:?}",
        last_use_dummy
    );
    assert!(
        last_use_dummy.seq > 0,
        "the walk stamps `visit_seq` into an unstamped location so that repeated dummy \
         positions are ordered; a zero sequence would mean the stamp was skipped: {:?}",
        last_use_dummy
    );
}
