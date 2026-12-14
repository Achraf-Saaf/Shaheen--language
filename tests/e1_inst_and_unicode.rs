//! E1-INST-1/2 + Unicode identifier canonicalization contract (Team 2).
//!
//! Section A pins the CURRENT folding policy as a contract (no migration):
//!   raw source identifier --fold-at-lexer--> canonical text --> Symbol identity
//!   --> mangling / LSP / lookup consumers receive folded text only.
//!
//! Section B proves the golden RequiredInstantiation behaviors through the
//! EXISTING monomorphization (no new machinery): dedup via instance cache,
//! and distinct instantiations per concrete type.

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast::{FunctionStatement, Identifier, Statement};
use shahin::ast_arena::{get_node_name, Node};
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mangling::type_name_to_encoding;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

// ---------------------------------------------------------------------
// Shared pipeline harness (public APIs only).
// ---------------------------------------------------------------------

fn parse(src: &str) -> shahin::ast::Program {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );
    program
}

fn analyze(
    src: &str,
) -> (
    shahin::intern::Arena<Node>,
    shahin::intern::NodeId,
    InternPool,
) {
    let program = parse(src);
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    (arena, root, pool)
}

fn to_mir(src: &str) -> Vec<shahin::mir::MirFunction> {
    let (arena, root, mut pool) = analyze(src);
    let mut semantic = SemanticArena::new();
    semantic.set_pool(pool);
    semantic.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&semantic);
    let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
    assert!(errors.is_empty(), "MIR errors: {:?}", errors);
    fns
}

fn first_function(program: &shahin::ast::Program) -> &FunctionStatement {
    for stmt in &program.statements {
        if let Some(f) = stmt.as_any().downcast_ref::<FunctionStatement>() {
            return f;
        }
    }
    panic!("no top-level FunctionStatement");
}

// =====================================================================
// SECTION A — Unicode identifier canonicalization CONTRACT
// (documents current behavior; any change requires a separate ADR)
// =====================================================================

#[test]
fn a1_fold_happens_exactly_once_at_lexer() {
    // Raw source uses ة أ ى spellings; the parser-visible name is the folded form.
    let program = parse("دالة مكتبة<ت>(قيمة: ت) -> ت { رجع قيمة }");
    let f = first_function(&program);
    assert_eq!(
        f.name.value, "مكتبه",
        "ة must fold to ه at the lexer (single fold point)"
    );
}

#[test]
fn a2_variant_spellings_collide_to_one_identifier_text() {
    // The whole point of folding: both spellings lex to IDENTICAL text, so they
    // intern to one SymbolId downstream. Declared with ة, referenced with ه.
    let src = "دالة مكتبة<ت>(قيمة: ت) -> ت { رجع قيمة } مكتبه::<عدد>(5)";
    let program = parse(src);
    // Both spellings in ONE program: decl uses ة, second fn name uses ه.
    // After lexing their names must be byte-identical ⇒ one SymbolId on intern.
    let src2 = "دالة مكتبة(س: عدد) -> عدد { رجع س } دالة مكتبه(س: عددي) -> عددي { رجع س }";
    let prog2 = parse(src2);
    let names: Vec<String> = prog2
        .statements
        .iter()
        .filter_map(|s| {
            s.as_any()
                .downcast_ref::<FunctionStatement>()
                .map(|f| f.name.value.clone())
        })
        .collect();
    assert_eq!(names.len(), 2);
    assert_eq!(
        names[0], names[1],
        "variant spellings must fold to identical identifier text"
    );
    let _ = first_function(&prog2);
}

#[test]
fn a3_no_double_fold_on_canonical_text() {
    // Already-canonical text passes through unchanged (fold must be idempotent).
    let program = parse("دالة مكتبه(س: عدد) -> عدد { رجع س }");
    let f = first_function(&program);
    assert_eq!(f.name.value, "مكتبه");
}

#[test]
fn a4_harakat_inside_identifiers_are_preserved_today() {
    // CURRENT behavior (decision deferred): diacritics inside an identifier are
    // kept, so مَكتبه ≠ مكتبه at text level. Pinned so a future Harakat ADR is deliberate.
    let src = "دالة \u{0645}\u{64E}\u{0643}\u{62A}\u{628}\u{647}(س: عدد) -> عدد { رجع س }";
    let program = parse(src);
    let f = first_function(&program);
    assert!(
        f.name
            .value
            .chars()
            .any(|c| ('\u{64B}'..='\u{65F}').contains(&c)),
        "harakat expected to survive inside identifiers under current policy"
    );
}

#[test]
fn a5_mangling_type_suffixes_are_ascii_and_stable() {
    // Consumers never mangle raw Arabic for BUILTIN types: stable ASCII codes.
    // E1-INST-2 AUDIT VERDICT: type_name_to_encoding has ZERO production callers\n    // (only its own stale unit tests) => VESTIGIAL legacy/test artifact.\n    // Pinned here so any future consumer shows up as a behavior change.\n    // Cleanup candidate for E1.5/Legacy — do NOT delete yet (director order).\n    assert_eq!(type_name_to_encoding("عددي"), "w_x639x62fx62fx64a", "vestigial table: unknown spelling sanitizes");
    assert_eq!(type_name_to_encoding("نص"), "ns");
    // FINDING (pinned): منطقي is NOT in the encoding table — falls to sanitizer hex form.`n    // Table gap documented in report; fixing requires ADR-level spelling audit.`n    assert_eq!(type_name_to_encoding("منطقي"), "w_x645x646x637x642x64a");
}

#[test]
fn a6_arena_symbol_uses_folded_form() {
    // Symbol identity downstream of the lexer sees ONLY folded text.
    let (arena, _root, mut pool) = analyze("دالة مكتبة(س: عدد) -> عدد { رجع س }");
    let folded = pool.intern("مكتبه");
    let mut saw = false;
    for (_id, node) in arena.iter() {
        if let Node::FunctionDeclaration { name, .. } = node {
            if get_node_name(node) == Some(folded) {
                saw = true;
            }
        }
    }
    assert!(
        saw,
        "arena must register the function under the FOLDED symbol"
    );
}

// =====================================================================
// SECTION B — E1-INST golden proofs over EXISTING monomorphization
// =====================================================================

const IDENTITY_DECL: &str = "دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة } ";

fn identity_variants(src: &str) -> Vec<String> {
    let full = format!("{} {}", IDENTITY_DECL, src);
    to_mir(&full)
        .iter()
        .filter_map(|f| f.name.clone())
        // E1-INST-3 harness fix (classification C): the lexer folds ة -> ه, so
        // the mangled instance name is هويه__ad (folded ه), not هوية__ad.
        // The source may spell it with ة, but the produced symbol uses ه.
        .filter(|n| n.starts_with("هويه__"))
        .collect()
}

#[test]
fn b1_same_type_calls_instantiate_once() {
    // Director's golden test #1: هوية(5) + هوية(10) ⇒ ONE identity<i64>.
    let variants = identity_variants("دالة البداية() -> عددي { هوية(5) + هوية(10) }");
    assert_eq!(
        variants.len(),
        1,
        "instance cache must dedup: {:?}",
        variants
    );
    assert!(
        variants[0].contains("ad"),
        "concrete type must be Number/i64 encoding 'ad': {:?}",
        variants
    );
}

#[test]
fn b2_distinct_types_instantiate_distinctly() {
    // Director's golden test #2: هوية(5) + هوية("abc") ⇒ identity<i64> AND identity<نص>.
    let variants =
        identity_variants("دالة البداية() -> عدد { هوية(5) } دالة ثانية() -> نص { هوية(\"abc\") }");
    assert_eq!(
        variants.len(),
        2,
        "distinct concrete types need distinct instances: {:?}",
        variants
    );
    let has_int = variants.iter().any(|v| v.contains("ad"));
    let has_str = variants.iter().any(|v| v.contains("ns"));
    assert!(
        has_int && has_str,
        "expected one i64 and one Str instance: {:?}",
        variants
    );
}

#[test]
fn b3_arabic_generic_fn_end_to_end_through_monomorphizer() {
    // Arabic identifiers survive template registration, instantiation and mangling.
    let variants = identity_variants("دالة البداية() -> عددي { هوية(7) }");
    assert_eq!(variants.len(), 1);
}

// =====================================================================
// SECTION C — E1-INST-1/2-B: Harness Parity Investigation result
//
// DIVERGENCE POINT (evidence chain):
//   src/arena_to_mir.rs:848-854  consumer: legacy InstantiationTarget
//     variants (FunctionName/TypeName) handled ONLY under #[cfg(test)];
//     not(test) => `_ => continue` (silent skip).
//   src/semantic_arena.rs        producer: 8 cfg(test) sites around
//     instantiation_requests construction.
//   Consequence: lib unit tests (cfg(test)) exercise a PARALLEL legacy
//   producer->consumer channel; the public pipeline / production binary
//   (not(test)) performs NO generic instantiation for these programs
//   (zero RequiredInstantiation, zero errors). I8.x green status
//   therefore over-claims production monomorphization coverage.
//
// DIRECTOR RULE APPLIED: harness/test-contract fix only; NO production
// change from Team 2. The ignored test below is the acceptance gate for
// the unified (canonical-only) channel decided by the director/Team 1.
// =====================================================================

#[test]
fn c1_external_pipeline_monomorphizes_generics() {
    // Acceptance: identical source must produce foo__<enc> through the PUBLIC
    // pipeline exactly like the internal cfg(test) channel does today.
    let variants = {
        let fns =
            to_mir("دالة هوية<ت>(قيمة: ت) -> ت { رجع قيمة } دالة البداية() -> عددي { هوية(42) }");
        fns.iter()
            .filter_map(|f| f.name.clone())
            .filter(|n| n.starts_with("هويه__"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        variants.len(),
        1,
        "public pipeline must instantiate once: {:?}",
        variants
    );
}
// =====================================================================
// SECTION D — E1-INST-3: Production Generic Proof (acceptance gates)
//
// Blocked by Team 1's channel unification (see SECTION C). These are the
// director's golden scenarios, expressed against the PUBLIC pipeline.
// Un-ignore in order D1 -> D2 -> D3 when cfg(test) legacy channel dies.
// =====================================================================

#[test]
fn d1_inferred_call_specializes_in_production() {
    let fns = to_mir("دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية(42) }");
    let inst: Vec<_> = fns
        .iter()
        .filter_map(|f| f.name.clone())
        .filter(|n| n.starts_with("الهويه__"))
        .collect();
    assert_eq!(
        inst.len(),
        1,
        "T=عددی must yield exactly identity<number>: {:?}",
        inst
    );
}

#[test]
fn d2_explicit_and_inferred_share_one_instance_key() {
    // ::<عدد> (canonical numeric type) and bare الهوية(42) must converge to the
    // SAME InstanceKey. NOTE: استُخدم سابقاً ::<عددی>، لكن عددى ليست اسماً نوعياً
    // قانونياً (canonical هو "عدد" — انظر LANGUAGE_GRAMMAR.md و language_dictionary).
    // per director: لا alias لـ عددی؛ صُحّح الاختبار إلى الاسم canonical.
    let a = {
        let fns = to_mir(
            "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية::<عدد>(42) }",
        );
        let mut v: Vec<_> = fns
            .iter()
            .filter_map(|f| f.name.clone())
            .filter(|n| n.starts_with("الهويه__"))
            .collect();
        v.sort();
        v
    };
    let b = {
        let fns =
            to_mir("دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية(42) }");
        let mut v: Vec<_> = fns
            .iter()
            .filter_map(|f| f.name.clone())
            .filter(|n| n.starts_with("الهويه__"))
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        a, b,
        "explicit and inferred must reach identical instance identity"
    );
    assert_eq!(
        a,
        vec!["الهويه__ad"],
        "explicit+inferred must converge to number instance"
    );
}

#[test]
fn d3_production_dedup_and_distinct_types() {
    let src = "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية(42) + الهوية(7) + الهوية(100) }";
    let mir1 = to_mir(src);
    let ints = mir1
        .iter()
        .filter_map(|f| f.name.clone())
        .filter(|n| n.starts_with("الهويه__"))
        .count();
    assert_eq!(ints, 1, "three same-type calls => ONE cached instance");
    // src2 combines the number call (from the first fn) with a text call so a
    // second, distinct instance is expected alongside the number one.
    let src2 = format!(
        "{} دالة البداية() -> عددي {{ الهوية(42) }} دالة ثانية() -> نص {{ الهوية(\"a\") }}",
        "دالة الهوية<ت>(س: ت) -> ت { رجع س } "
    );
    let mir2 = to_mir(&src2);
    let both = mir2
        .iter()
        .filter_map(|f| f.name.clone())
        .filter(|n| n.starts_with("الهويه__"))
        .count();
    assert_eq!(both, 2, "text call adds a second distinct instance");
}

// =====================================================================
// TURBOFISH — explicit ::<...> regression (director-authorized, 2026-08-28)
// =====================================================================

// Requirement (1): explicit ::<عدد> parses and yields a valid instance.
#[test]
fn t1_turbofish_explicit_number_parses() {
    let src = "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية::<عدد>(42) }";
    let fns = to_mir(src);
    let inst: Vec<_> = fns
        .iter()
        .filter_map(|f| f.name.clone())
        .filter(|n| n.starts_with("الهويه__"))
        .collect();
    assert_eq!(
        inst,
        vec!["الهويه__ad"],
        "explicit ::<عدد> must produce number instance"
    );
}

// Requirement (2): inferred الهوية(42) still works.
#[test]
fn t2_turbofish_inferred_still_works() {
    let src = "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية(42) }";
    let fns = to_mir(src);
    let inst: Vec<_> = fns
        .iter()
        .filter_map(|f| f.name.clone())
        .filter(|n| n.starts_with("الهويه__"))
        .collect();
    assert_eq!(
        inst,
        vec!["الهويه__ad"],
        "inferred must produce number instance"
    );
}

// Requirement (3): explicit ::<عدد> and inferred الهوية(42) reach the SAME
// instance/cache key (identical mangled identity => shared cache).
#[test]
fn t3_turbofish_explicit_equals_inferred_key() {
    let explicit = {
        let fns = to_mir(
            "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية::<عدد>(42) }",
        );
        let mut v: Vec<_> = fns
            .iter()
            .filter_map(|f| f.name.clone())
            .filter(|n| n.starts_with("الهويه__"))
            .collect();
        v.sort();
        v
    };
    let inferred = {
        let fns =
            to_mir("دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية(42) }");
        let mut v: Vec<_> = fns
            .iter()
            .filter_map(|f| f.name.clone())
            .filter(|n| n.starts_with("الهويه__"))
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        explicit, inferred,
        "explicit and inferred must yield identical instance identity"
    );
    assert_eq!(explicit, vec!["الهويه__ad"]);
}

// Requirement (4): malformed/incomplete turbofish must be rejected with a
// diagnostic, not silently mis-parsed.
#[test]
fn t4_turbofish_malformed_rejected() {
    for bad in [
        "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية::< (42) }",
        "دالة الهوية<ت>(س: ت) -> ت { رجع س } دالة البداية() -> عددي { الهوية::<> (42) }",
    ] {
        // parse() asserts parser.errors().is_empty() — a malformed turbofish must
        // NOT parse cleanly, so we expect this to be rejected upstream.
        let lexer = Lexer::new(bad);
        let mut session = CompilerSession::default();
        let file_id = FileId::new();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let _ = parser.parse_program();
        assert!(
            !parser.errors().is_empty(),
            "malformed turbofish must be rejected: {:?}",
            bad
        );
    }
}
