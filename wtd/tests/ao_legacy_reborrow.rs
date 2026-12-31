//! AO-LEGACY-REBORROW-FALSE-REJECT-01 — the default (legacy) path must tell a
//! legal reborrow apart from a stale-holder use.
//!
//! Measured before the repair (`.temp/slice158/e1_no_stale_use.legacy.out`):
//! `متغير ب = &متحرك س; اطبع(*ب); متغير ب2 = &متحرك س;` was rejected with
//! `E30002` at the second borrow, although `ب`'s last use precedes it (rustc's
//! NLL accepts; the arena route accepted, compiled and printed 5 then 5). Root
//! cause: the legacy declaration never told `OwnershipSystem` which variable
//! holds the borrow (`holder` stayed `None`), so `nll_end_for` fell back to the
//! borrowed variable's *own* last use — later `اطبع(*ب2); أرجع س;` kept the
//! first borrow alive forever.
//!
//! The repair has two halves, both pinned here:
//!   1. `متغير <holder> = &...` attaches the holder it declares.
//!   2. A borrow that still reads dead at a second borrow site is re-judged at
//!      scope exit against the completed last-use map
//!      (`OwnershipSystem::resolve_deferred_borrow_conflicts`), so a *later*
//!      use of the old holder revives the pair exactly as rustc would.
//!
//! No ownership rule changed: every illegal shape below still rejects, with the
//! same diagnostic text and the same anchor as before the repair.

use shahin::SemanticAnalyzer;

/// The default CLI shape: legacy `SemanticAnalyzer` over the parsed program,
/// with the source text injected so AST spans resolve to real line/column —
/// the same authority `main.rs` installs. Without it every span is `(0, 0)`
/// and NLL ordering cannot be expressed (the cells would test the wrong thing).
fn legacy_errors(source: &str) -> Vec<String> {
    let file_id = shahin::source_manager::FileId::new();
    let mut sm = shahin::source_manager::SourceManager::new();
    sm.add_file_with_id(
        file_id,
        std::path::PathBuf::from("probe.sha"),
        source.to_string(),
    );

    let lexer = shahin::lexer::Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );

    let mut analyzer =
        SemanticAnalyzer::with_stdlib(shahin::stdlib_loader::get_stdlib_header(None))
            .with_span_source(std::rc::Rc::new(sm));
    analyzer.analyze(&program);
    analyzer.errors().iter().map(ToString::to_string).collect()
}

fn has_conflict(errs: &[String]) -> bool {
    errs.iter().any(|e| e.contains("تعارض في الإقتراض"))
}

fn borrow_related(errs: &[String]) -> Vec<&String> {
    errs.iter()
        .filter(|e| e.contains("اقتراض") || e.contains("استعارة") || e.contains("تعديل المتغير"))
        .collect()
}

fn foo(body: &str) -> String {
    format!("دالة foo() {{\n    متغير س = 5;\n{}\n}}", body)
}

// ── The legal half (P6/T16 in `ownership_r3b6.rs`) ──────────────────────────

#[test]
fn legal_reborrow_after_holder_last_use_is_accepted() {
    let src =
        foo("    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب2);");
    let errs = legacy_errors(&src);
    assert!(
        borrow_related(&errs).is_empty(),
        "a reborrow after ب's last use is legal (rustc NLL, arena accepts): {:?}",
        borrow_related(&errs)
    );
}

#[test]
fn legal_reborrow_with_later_use_of_the_borrowed_variable_is_accepted() {
    // The measured witness: `أرجع س` after the reborrow used to keep the first
    // borrow alive through the `None`-holder fallback.
    let src = "دالة foo() -> عدد {\n    متغير س = 5;\n    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب2);\n    أرجع س;\n}";
    let errs = legacy_errors(src);
    assert!(
        borrow_related(&errs).is_empty(),
        "reading س after the reborrow does not extend ب's borrow: {:?}",
        borrow_related(&errs)
    );
}

// ── The illegal half: stale holder (P8/T15) ─────────────────────────────────

#[test]
fn stale_holder_use_after_reborrow_still_rejects() {
    // ب is read again after `ب2` borrowed the same place: the two borrows
    // overlap. The forward walk cannot see that use yet; the scope-exit
    // re-judgement must.
    let src =
        foo("    متغير ب = &متحرك س;\n    اطبع(*ب);\n    متغير ب2 = &متحرك س;\n    اطبع(*ب);");
    let errs = legacy_errors(&src);
    assert!(
        has_conflict(&errs),
        "the deferred pair must be rejected once ب's later use is known: {:?}",
        errs
    );
}

#[test]
fn stale_holder_use_in_block_still_rejects() {
    // The second borrow sits in a nested block and the old holder is used
    // after it: same overlap, decided at the nested borrow site (the holder
    // had no use yet there).
    let src = "دالة foo() -> عدد {\n    متغير س = 5;\n    متغير ب = &متحرك س;\n    اذا (صحيح) {\n        متغير ب2 = &متحرك س;\n        اطبع(*ب2);\n    }\n    اطبع(*ب);\n    أرجع س;\n}";
    let errs = legacy_errors(src);
    assert!(
        has_conflict(&errs),
        "a live holder overlapping a nested &mut must reject: {:?}",
        errs
    );
}

#[test]
fn outer_borrow_revived_after_inner_reborrow_rejects() {
    // Cross-scope deferral: the old holder already has a use *before* the block,
    // so the forward walk reads it dead at the inner borrow and must keep the
    // pair pending past the inner scope exit. The use after the block revives
    // it, so the verdict lands when the outer scope closes.
    let src = "دالة foo() -> عدد {\n    متغير س = 5;\n    متغير ب = &متحرك س;\n    اطبع(*ب);\n    اذا (صحيح) {\n        متغير ب2 = &متحرك س;\n        اطبع(*ب2);\n    }\n    اطبع(*ب);\n    أرجع س;\n}";
    let errs = legacy_errors(src);
    assert!(
        has_conflict(&errs),
        "an outer borrow revived after the inner block overlaps it: {:?}",
        errs
    );
}

#[test]
fn outer_borrow_not_revived_after_inner_reborrow_is_accepted() {
    // Same shape without the later use of ب: the inner reborrow is legal.
    let src = "دالة foo() -> عدد {\n    متغير س = 5;\n    متغير ب = &متحرك س;\n    اطبع(*ب);\n    اذا (صحيح) {\n        متغير ب2 = &متحرك س;\n        اطبع(*ب2);\n    }\n    أرجع س;\n}";
    let errs = legacy_errors(src);
    assert!(
        borrow_related(&errs).is_empty(),
        "ب is dead at the inner borrow and never revived: {:?}",
        borrow_related(&errs)
    );
}

#[test]
fn deferred_shared_then_mut_borrow_revived_rejects() {
    // The deferred path must reproduce the *kind-specific* diagnostic: a shared
    // borrow that is dead at the second site and revived by a later use still
    // blocks `&متحرك` with `MutBorrowWhileSharedBorrow`, not a generic conflict.
    let src = "دالة foo() -> عدد {\n    متغير س = 5;\n    متغير ب = &س;\n    اطبع(*ب);\n    اذا (صحيح) {\n        متغير ب2 = &متحرك س;\n        اطبع(*ب2);\n    }\n    اطبع(*ب);\n    أرجع س;\n}";
    let errs = legacy_errors(src);
    assert!(
        errs.iter().any(|e| e.contains("لا يمكن إنشاء اقتراض متغير")),
        "reviving a shared borrow must block the &متحرك with its own message: {:?}",
        errs
    );
}

// ── Guards: the repair must not weaken existing rejections ──────────────────

#[test]
fn two_unused_mut_borrows_still_conflict() {
    // No holder use at all: the borrow is live for its whole scope, exactly as
    // before the repair (P1 expects rejection).
    let src = foo("    متغير ب1 = &متحرك س;\n    متغير ب2 = &متحرك س;");
    let errs = legacy_errors(&src);
    assert!(
        has_conflict(&errs),
        "two &متحرك of the same place must conflict: {:?}",
        errs
    );
}

#[test]
fn write_while_mut_borrow_live_still_rejects() {
    let src = foo("    متغير ب = &متحرك س;\n    س = 7;");
    let errs = legacy_errors(&src);
    assert!(
        errs.iter().any(|e| e.contains("لا يمكن تعديل المتغير")),
        "a write while the holder is live must reject: {:?}",
        errs
    );
}

#[test]
fn mut_borrow_while_shared_holder_live_still_rejects() {
    let src = foo("    متغير ب = &س;\n    متغير ب2 = &متحرك س;");
    let errs = legacy_errors(&src);
    assert!(
        errs.iter().any(|e| e.contains("لا يمكن إنشاء اقتراض متغير")),
        "a &متحرك while a shared holder is live must reject: {:?}",
        errs
    );
}
