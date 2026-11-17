//! R3-B.6 — Differential against rustc invariants (RFC §5 R3-B.6)
//!
//! Each probe P1..P9 from the RFC §2 evidence table encodes the SAME scenario
//! the rustc borrow checker accepts/rejects, run through the FULL Shahin
//! pipeline (parser → normalizer → convert → semantic → OwnershipPass) with
//! REAL source spans (the B.4-style harness — dummy (0,0) locations cannot
//! express NLL "write after the holder's last use").
//!
//! The verdict is compared against rustc's expected behavior:
//!   - match  → parity (green)
//!   - Shahin rejects what rustc accepts → CONSERVATIVE deviation (allowed, documented)
//!   - Shahin accepts what rustc rejects → UNSOUND deviation (must be fixed / flagged)
//!
//! EXCEPTION (decision B1, E1): P8/T15 are pinned as *documented walk-level
//! acceptance* — the forward walk has no dead-holder rule by #124 — and the
//! end-to-end refusal of exactly that program is pinned separately in
//! tests/e1_dead_holder_terminal_rejection.rs. See
//! docs/compiler/AO-E1-DEAD-HOLDER-RULE-GAP.md.
//!
//! Invariant dispositions under test (RFC §9 decisions):
//!   borrow_set            → INSPIRE / ADAPT
//!   places_conflict       → TAKE
//!   kill_borrows_on_place → TAKE
//!   region inference      → DEFER (REJECT for full NLL)
//!   two-phase borrows     → DEFER
//!   Polonius              → REJECT

use shahin::ast_arena::Node;
use shahin::convert::{convert_program_with_resolver, SourceSpanResolver};
use shahin::intern::{Arena, InternPool, NodeId, SpanTable, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::{FileId, SourceManager, SourceSpan};
use std::collections::HashMap;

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

fn run_ownership_pass_with_spans(
    source: &str,
) -> (OwnershipPass, Arena<Node>, SpanTable, InternPool) {
    let id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(id, std::path::PathBuf::from("r3b6.sha"), source.to_string());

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

fn foo_with_fields(statements: &str) -> String {
    format!(
        "دالة foo() {{\n    هيكل صف {{ أ: عدد, ب: عدد }}\n    متغير كائن = صف {{ أ: 1, ب: 2 }};\n{}\n}}",
        statements
    )
}

fn foo_with_scalar(statements: &str) -> String {
    format!("دالة foo() {{\n    متغير س = 5;\n{}\n}}", statements)
}

// P1: `&متحرك س` twice → rustc: error.
#[test]
fn r3b6_p1_mut_borrow_scalar_twice_conflicts() {
    let source = foo_with_scalar("    متغير ب1 = &متحرك س;\n    متغير ب2 = &متحرك س;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "P1: rustc rejects two &mut borrows of the same scalar"
    );
}

// P2: read `س` while `&متحرك س` live → rustc: error.
#[test]
fn r3b6_p2_read_while_mut_borrowed_errors() {
    let source = foo_with_scalar("    متغير ب = &متحرك س;\n    اطبع(س);");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "P2: rustc rejects reading a variable while &mut is live"
    );
}

// P3: write `س` while `&متحرك س` live → rustc: error.
#[test]
fn r3b6_p3_write_while_mut_borrowed_errors() {
    let source = foo_with_scalar("    متغير ب = &متحرك س;\n    س = 10;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "P3: rustc rejects writing a variable while &mut is live"
    );
}

// P4: write `كائن.ب` while `&متحرك كائن.أ` live → rustc: valid (disjoint fields).
#[test]
fn r3b6_p4_write_disjoint_field_while_field_borrowed_valid() {
    let source = foo_with_fields("    متغير ب = &متحرك كائن.أ;\n    كائن.ب = 99;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "P4: rustc allows writing a disjoint field while another field is &mut-borrowed"
    );
}

// P5: reassign `كائن` while `&متحرك كائن.أ` live → rustc: error.
#[test]
fn r3b6_p5_write_root_while_field_borrowed_errors() {
    let source = foo_with_fields("    متغير ب = &متحرك كائن.أ;\n    كائن = صف { أ: 3, ب: 4 };");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "P5: rustc rejects reassigning the root while a field is &mut-borrowed"
    );
}

// P6: reborrow after last use → rustc: valid.
#[test]
fn r3b6_p6_reborrow_after_last_use_valid() {
    let source =
        foo_with_scalar("    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "P6: rustc allows reborrowing after the holder's last use (NLL)"
    );
}

// P7: write while `&س` (shared) live → rustc: error.
#[test]
fn r3b6_p7_write_while_shared_borrowed_errors() {
    let source = foo_with_scalar("    متغير ب = &س;\n    س = 10;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "P7: rustc rejects writing a variable while a shared borrow is live"
    );
}

// P8: use old holder after reborrow → rustc: error.
// DECISION B1 (E1): the forward walk has no dead-holder rule by #124; the
// refusal is pinned at the terminal pipeline instead (legacy E30002 conflict,
// arena MIR NLL) — tests/e1_dead_holder_terminal_rejection.rs.
#[test]
fn r3b6_p8_use_old_holder_after_reborrow_walk_is_forward_only() {
    let source = foo_with_scalar(
        "    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب);",
    );
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "P8: the forward walk is documented to accept this shape (#124); the \
         end-to-end refusal is pinned in e1_dead_holder_terminal_rejection.rs"
    );
}

// P9: read `كائن.ب` while `&متحرك كائن.أ` live → rustc: valid (disjoint read).
#[test]
fn r3b6_p9_read_disjoint_field_while_field_borrowed_valid() {
    let source = foo_with_fields("    متغير ب = &متحرك كائن.أ;\n    اطبع(كائن.ب);");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "P9: rustc allows reading a disjoint field while another field is &mut-borrowed"
    );
}

// T-matrix extras not already implied by P1..P9 (RFC §6).
// T1/T3/T4/T6 (borrow registration conflicts) — scalar/root variants.
#[test]
fn r3b6_t1_same_field_mut_twice_conflicts() {
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن.أ;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "T1: two &mut borrows of the same field must conflict"
    );
}

#[test]
fn r3b6_t2_disjoint_field_mut_borrows_valid() {
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن.ب;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(pass.valid(), "T2: &mut of disjoint fields must be valid");
}

#[test]
fn r3b6_t3_borrow_root_while_field_borrowed_conflicts() {
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &متحرك كائن;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "T3: &mut whole struct while a field is borrowed must conflict"
    );
}

#[test]
fn r3b6_t4_borrow_field_while_root_borrowed_conflicts() {
    let source = foo_with_fields("    متغير م1 = &متحرك كائن;\n    متغير م2 = &متحرك كائن.أ;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "T4: &mut field while whole struct is borrowed must conflict"
    );
}

#[test]
fn r3b6_t5_shared_same_field_twice_valid() {
    let source = foo_with_fields("    متغير م1 = &كائن.أ;\n    متغير م2 = &كائن.أ;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T5: two shared borrows of the same field must be valid"
    );
}

#[test]
fn r3b6_t6_mut_then_shared_same_field_conflicts() {
    let source = foo_with_fields("    متغير م1 = &متحرك كائن.أ;\n    متغير م2 = &كائن.أ;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "T6: shared borrow after &mut of the same field must conflict"
    );
}

#[test]
fn r3b6_t10_write_after_borrow_then_deref_errors() {
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    س = 5;\n    اطبع(*ص);");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        !pass.valid(),
        "T10: write while the &mut borrow is still live (used later) must error"
    );
}

#[test]
fn r3b6_t11_two_prints_then_write_valid() {
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    اطبع(ص);\n    اطبع(ص);\n    س = 5;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T11: write after the borrow's last use must be valid (NLL)"
    );
}

#[test]
fn r3b6_t13_deref_after_mut_borrow_valid() {
    let source = foo_with_scalar("    متغير ص = &متحرك س;\n    اطبع(*ص);");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T13: dereferencing the mutable reference must be valid"
    );
}

#[test]
fn r3b6_t14_read_while_shared_borrowed_valid() {
    let source = foo_with_scalar("    متغير ب = &س;\n    اطبع(س);");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T14: reading while a shared borrow is live must be valid"
    );
}

// DECISION B1 (E1): same shape as P8 — walk-level rule absent by #124.
#[test]
fn r3b6_t15_use_old_holder_after_reborrow_walk_is_forward_only() {
    let source = foo_with_scalar(
        "    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب);",
    );
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T15: the forward walk is documented to accept this shape (#124); the \
         end-to-end refusal is pinned in e1_dead_holder_terminal_rejection.rs"
    );
}

#[test]
fn r3b6_t16_reborrow_after_last_use_valid() {
    let source =
        foo_with_scalar("    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;");
    let (pass, _, _, _) = run_ownership_pass_with_spans(&source);
    assert!(
        pass.valid(),
        "T16: reborrow after the holder's last use must be valid"
    );
}
