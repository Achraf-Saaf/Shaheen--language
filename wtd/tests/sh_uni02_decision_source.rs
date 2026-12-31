//! SH-UNIFICATION-01 / master-program stage 2 (#84) — ownership has ONE decision
//! source.
//!
//! The decree forbids a second semantic analyzer and a silent fallback between
//! engines. On the Arena route the ownership question is answered by **five
//! halt-capable sites** in `src/main.rs`, and they do not read the same thing:
//!
//! | # | site | CLI line | input artifact | ownership facts it uses |
//! |---|------|----------|----------------|-------------------------|
//! | 1 | `OwnershipPass` | `:1377` | Arena AST | `type_prop_map`, `ownership_signatures`, the **span table**, its own walk state |
//! | 2 | `ArenaToMir` lowering | `:1463` | Arena AST → MIR | rejection of shapes it cannot lower |
//! | 3 | NLL probe (`nll::validate_nll` + `validate_moves`) | `:1527` | **pre-elaboration** MIR | a `FactDatabase` built **from that MIR** |
//! | 4 | `check_arena_borrow_conflicts` | `:1876` | MIR | `mir.borrows` + its own CFG scan |
//! | 5 | `ownership_gate::OwnershipForward` | `:1929` | **shipping** MIR | the arena's `canonical` borrow/move fact tables |
//!
//! Sites 1 and 5 are the pair the stage demands be proved: the walk that decides
//! moves and borrows on the AST, and the gate that decides them on the artifact
//! the backend consumes. They read *different* artifacts, so agreement today is
//! not the same as one source of truth — and the earlier CLI measurement
//! (`0 programs decided twice`) could not see disagreement at all, because the
//! pipeline halts at the first site and the later sites never run.
//!
//! This contract therefore measures the triangulation directly: every program is
//! handed to **all five** sites regardless of what an earlier site said, and the
//! required properties are stated as (a) the safety direction can never be lost
//! (any site that speaks stops the build), (b) the sites must not *contradict* —
//! a site that accepts what another refuses is either a hole or a false reject,
//! and (c) the tooling surface must not report a verdict the compiler does not
//! hold (`lsp::lint::analyze` runs site 1 and nothing below it).
//!
//! The measurement found a fourth thing to fix, and it was not a second *site* but
//! a second *configuration of the same site*. Site 1 is position-sensitive: the NLL
//! last-use rule orders uses by the span table, so the answer depends on what the
//! caller hands it. The shipping route handed it nothing, and — the deeper half —
//! converted the tree through `convert_program`, i.e. `NullResolver`, so even the
//! table it could have handed was all `Span::dummy()` (`src/convert.rs:27-32,86,95`).
//! The editor and the certified guard convert with a `SourceManager`-backed
//! resolver and hand the table over (`src/lsp/lint.rs:112,188`,
//! `src/ownership_guard.rs:40-82`). Same program, same engine, two answers: on
//! `compiler/lexer_state.sha` the CLI walk accepted and the IDE walk refused.
//! Repaired as `AO-SPAN-SINGLE-SOURCE-01` + `AO-OWNERSHIP-SINGLE-CONFIG-01` in
//! `src/main.rs`; `sd2_09` now pins the repaired contract by comparing the walk's
//! verdict inside the real compiler binary with the in-process walk, program by
//! program, and `sd2_10` pins the configuration in the source so it cannot rot.
//!
//! STAGE 3 (2026-11-05) corrected the reading of the `lexer_state` witness
//! itself. `sd2_07`/`sd2_08` had recorded "the walk and the gate both refuse
//! this program with two borrow-live findings", and that was measurably true —
//! but the refusal was `OGA-NLL` misfiring on parameters: they are declared
//! storage without explicit `StorageLive` markers, so every `ف(س: &هيكل)` was
//! classified as an evidence gap and the gate answered `Unavailable`
//! (`AO-NLL-PARAM-STORAGE-01`). Two sites agreeing on a false refusal is not
//! triangulation; it is one wrong fact observed twice. With the coverage rule
//! narrowed to what the MIR declares, the program is accepted end to end and
//! the cells are restated accordingly — with the identity check kept alive on a
//! program that really does have a borrow conflict.

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_arena::Node;
use shahin::borrow_check::{check_arena_borrow_conflicts, ArenaBorrowConflictResult};
use shahin::compiler_session::CompilerSession;
use shahin::convert::{convert_program_with_resolver, SourceSpanResolver};
use shahin::intern::{Arena, InternPool, NodeId, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::nll;
use shahin::normalizer::normalize_program;
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward, OwnershipInput,
};
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::{FileId, SourceManager, SourceSpan};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// ── The route, run site by site with nothing short-circuited ────────────────

/// One program through every ownership site. All fields are computed even when
/// an earlier site already refused, which is the only way to compare them.
#[derive(Clone)]
struct Route {
    label: String,
    pass_rejects: bool,
    pass_diags: usize,
    /// The same walk, configured the way **every** real surface now configures it:
    /// a span table built from a tree converted with a source-position resolver.
    /// `pass_rejects` beside it is the *unconfigured* engine (no table), kept only
    /// as the standing witness of what the shipping route used to run; a split
    /// between the two is the defect `AO-SPAN-SINGLE-SOURCE-01` closed.
    pass_with_spans_rejects: bool,
    pass_with_spans_diags: usize,
    lower_errors: usize,
    mir_functions: usize,
    nll_errors: usize,
    borrow_findings: usize,
    gate: &'static str,
    gate_diags: usize,
    /// The lowering refusal texts, kept verbatim: a lowering error that is an
    /// *ownership* refusal is a second authority, one that is a capability gap
    /// is not, and the text is the only way to tell them apart.
    lower_msgs: Vec<String>,
}

impl Route {
    /// Sites that produced an ownership finding, in the configuration the shipping
    /// route actually uses. `NoMIR` means the gate had nothing to read, which is a
    /// lowering outcome, not a gate agreement.
    fn spokes(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.pass_with_spans_rejects {
            v.push("PASS");
        }
        if self.lower_errors > 0 {
            v.push("LOWER");
        }
        if self.nll_errors > 0 {
            v.push("NLL");
        }
        if self.borrow_findings > 0 {
            v.push("BORROW");
        }
        if matches!(self.gate, "Reject" | "Unavailable") {
            v.push("GATE");
        }
        v
    }

    /// Did the route refuse this program at all?
    fn refused(&self) -> bool {
        !self.spokes().is_empty()
    }

    /// The same engine, two answers, because two surfaces configured it
    /// differently. This is the split a single decision source must not have.
    fn spans_split(&self) -> bool {
        self.pass_rejects != self.pass_with_spans_rejects
    }

    /// The orphan-verdict test: a site refused this program, yet the terminal
    /// authority (the ownership gate) accepted it. `NoMIR` means the gate never
    /// ruled, so it is not an orphan — it is a program that never reached it.
    fn orphan(&self) -> bool {
        self.refused() && self.gate == "Accept"
    }

    fn render(&self) -> String {
        format!(
            "[route] {}: pass={}({}) pass@spans={}({}) lower={} mir={} nll={} borrow={} gate={}({}) spokes={}",
            self.label,
            if self.pass_rejects { "REJECT" } else { "accept" },
            self.pass_diags,
            if self.pass_with_spans_rejects { "REJECT" } else { "accept" },
            self.pass_with_spans_diags,
            self.lower_errors,
            self.mir_functions,
            self.nll_errors,
            self.borrow_findings,
            self.gate,
            self.gate_diags,
            self.spokes().join("+")
        )
    }
}

struct Resolver<'a>(&'a SourceManager);

impl<'a> SourceSpanResolver for Resolver<'a> {
    fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
        let file = self.0.get(span.file)?;
        let start = file.line_col(span.start)?;
        let end = file.line_col(span.end).unwrap_or(start);
        Some((
            start.line as usize,
            start.column as usize,
            end.line as usize,
            end.column as usize,
        ))
    }
}

/// Front half of the arena route: parse → normalize → convert → analyze.
///
/// The pool stays *inside* the analyzer: `SemanticArena::take_pool` would leave
/// the analyzer holding an empty pool, and `ArenaToMir` resolves every operator
/// name through it — taking it would make every operator look unsupported. The
/// CLI never takes it, so neither does this instrument.
///
/// Returns `None` when the program cannot even be analyzed (an unresolved
/// import, for instance): that is a *semantic* refusal, upstream of ownership,
/// and it must not be counted as an ownership verdict.
fn analyze(source: &str, name: &str) -> Option<(Arena<Node>, NodeId, SemanticArena, SpanTable)> {
    let file_id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        file_id,
        PathBuf::from(format!("{}.sha", name)),
        source.to_string(),
    );

    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return None;
    }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) =
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &Resolver(&sm));
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    // Same stdlib authority as the CLI (`main.rs:1271`): without it every
    // prelude-backed operator lowers as unsupported and the instrument measures
    // a capability gap instead of an ownership decision.
    sema.set_stdlib_prelude(&shahin::stdlib_loader::get_stdlib_header(None));
    sema.analyze(&arena, root);
    if !sema.valid {
        return None;
    }
    Some((arena, root, sema, spans))
}

/// Run the AST ownership walk once. `spans` separates the *configured* engine from
/// the *unconfigured* one: with `Some` it is the walk as the CLI (`src/main.rs`,
/// `AO-OWNERSHIP-SINGLE-CONFIG-01`), the LSP (`src/lsp/lint.rs:188`) and
/// `ownership_guard` (`src/ownership_guard.rs:82`) all run it today; with `None` it
/// is the walk as the shipping route ran it before stage 2. The table is not
/// decoration — it is the ordering the NLL last-use rule reads, so an engine that
/// never receives it cannot see that a borrow is still live, and the same program
/// gets two answers for a reason that has nothing to do with the program.
///
/// The table is only as good as the tree it came from: this harness converts with
/// a `SourceManager` resolver, exactly as the repaired CLI now does, because a tree
/// converted through `NullResolver` yields an all-dummy table and the split is then
/// invisible in the harness while it is real in the compiler.
fn run_pass(
    arena: &Arena<Node>,
    root: NodeId,
    sema: &SemanticArena,
    symbol_strings: &HashMap<SymbolId, String>,
    spans: Option<&SpanTable>,
) -> (bool, usize) {
    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    pass.set_node_type_ids(
        sema.iter_node_type_ids()
            .map(|(n, tid)| (n, tid.0))
            .collect(),
    );
    pass.set_ownership_signatures(sema.ownership_signatures.clone());
    if let Some(s) = spans {
        pass.set_spans(s.clone());
    }
    pass.run(arena, root, symbol_strings.clone());
    (!pass.valid(), pass.diagnostics().len())
}

/// Hand one program to all five sites.
fn route(label: &str, source: &str) -> Option<Route> {
    let (arena, root, sema, spans) = analyze(source, label)?;

    let symbol_strings: HashMap<SymbolId, String> = (0..sema.pool().len())
        .map(|i| {
            let sym = SymbolId(i);
            (sym, sema.pool().get(sym).to_string())
        })
        .collect();

    // ── site 1: the AST ownership pass, as the CLI configures it (no spans) ──
    let (pass_rejects, pass_diags) = run_pass(&arena, root, &sema, &symbol_strings, None);

    // The same engine as the LSP and `ownership_guard` configure it (with spans).
    let (pass_with_spans_rejects, pass_with_spans_diags) =
        run_pass(&arena, root, &sema, &symbol_strings, Some(&spans));

    // ── site 2: MIR lowering ──
    let mut lower = ArenaToMir::new(&sema);
    let (mir_functions, lower_err_list) = lower.generate_mir(&arena, &sema, root);
    let lower_errors = lower_err_list.len();
    let lower_msgs = lower_err_list;

    // ── site 3: the NLL probe, on a clone of the pre-elaboration MIR ──
    let mut nll_errors = 0usize;
    for func in &mir_functions {
        let mut adapted = func.clone();
        nll::insert_automatic_drops(&mut adapted, &sema);
        nll_errors += nll::validate_nll(&adapted, &sema).len();
        nll_errors += nll::validate_moves(&adapted).len();
    }

    // ── site 4: the MIR borrow-conflict check ──
    let mut borrow_findings = 0usize;
    for func in &mir_functions {
        if let ArenaBorrowConflictResult::Pass = check_arena_borrow_conflicts(func) {
        } else {
            borrow_findings += 1;
        }
    }

    // ── site 5: the ownership gate, with the same tables the CLI builds ──
    let (gate, gate_diags) = if mir_functions.is_empty() {
        ("NoMIR", 0)
    } else {
        let input = OwnershipInput {
            type_props: sema.type_prop_map.clone(),
            receiver_kinds: HashMap::new(),
            arena: None,
            root: None,
            symbol_strings: Some(symbol_strings),
            node_type_ids: Some(
                sema.iter_node_type_ids()
                    .map(|(n, tid)| (n, tid.0))
                    .collect(),
            ),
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
        front_end_ownership_error: false,
        };
        let report = OwnershipForward::new(input).evaluate(&mir_functions);
        (
            match report.verdict {
                GateVerdict::Accept => "Accept",
                GateVerdict::Reject => "Reject",
                GateVerdict::Unavailable => "Unavailable",
            },
            report.diagnostics.len(),
        )
    };

    Some(Route {
        label: label.to_string(),
        pass_rejects,
        pass_diags,
        pass_with_spans_rejects,
        pass_with_spans_diags,
        lower_errors,
        mir_functions: mir_functions.len(),
        nll_errors,
        borrow_findings,
        gate,
        gate_diags,
        lower_msgs,
    })
}

fn corpus_roots() -> Vec<PathBuf> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    vec![
        manifest.join("compiler"),
        manifest.join("src/stdlib"),
        manifest.join("tests/ast_100"),
    ]
}

fn all_sha_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in corpus_roots() {
        out.extend(sha_files(&root));
    }
    out
}

fn sha_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().map_or(false, |e| e == "sha") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

// ── Fixtures on the overlapping axes ────────────────────────────────────────

/// Owned value moved twice: the axis both the walk and the gate model.
const USE_AFTER_MOVE: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ب = أ;
    متغير ج = أ;
    رجع 0
}
"#;

/// Nothing unsafe: every site must stay silent.
const CLEAN: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ب = أ;
    رجع 0
}
"#;

/// A move inside a loop body — the `ownsec_10` axis, where the walk has a
/// dedicated rule and the gate does not.
const MOVE_IN_LOOP: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    طالما (س) {
        متغير ب = أ;
    }
    رجع 0
}
"#;

/// A value borrowed, then moved while the borrow is live.
const BORROW_THEN_MOVE: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ر = &أ;
    متغير ج = أ;
    رجع 0
}
"#;

/// Two mutable aliases of the same value in one block.
const TWO_MUT_ALIASES: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ر1 = &mut أ;
    متغير ر2 = &mut أ;
    رجع 0
}
"#;

/// A move out of an indexed element — the shape the MIR producer currently
/// refuses as a capability limit rather than the ownership model refusing it.
const ELEMENT_MOVE: &str = r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = ["نص", "نص"];
    متغير ج = أ[0];
    رجع 0
}
"#;

fn case(label: &str, source: &str) -> Route {
    let r = route(label, source).unwrap_or_else(|| {
        panic!(
            "{}: fixture must analyze; it is a fixture, not corpus",
            label
        )
    });
    eprintln!("{}", r.render());
    r
}

// ── Cells ───────────────────────────────────────────────────────────────────

/// The instrument must actually run all five sites. If the clean program does
/// not reach the gate, every other measurement here is vacuous.
#[test]
fn sd2_01_all_five_sites_are_reached_for_one_program() {
    let r = case("clean", CLEAN);
    assert_eq!(r.lower_errors, 0, "{}", r.render());
    assert_eq!(r.mir_functions, 1, "{}", r.render());
    assert_eq!(r.gate, "Accept", "{}", r.render());
    assert!(
        !r.pass_rejects && r.nll_errors == 0 && r.borrow_findings == 0,
        "a sound program must not be refused by any site: {}",
        r.render()
    );
}

/// The map on the move axis: which sites speak for a double move. Recorded, not
/// yet prescribed — stage 2 has to see the overlap before deciding where the one
/// authority lives. What is prescribed is that the route refuses the program.
#[test]
fn sd2_02_use_after_move_is_refused_and_the_site_vector_is_recorded() {
    let r = case("use_after_move", USE_AFTER_MOVE);
    assert!(
        r.refused(),
        "a double move must be refused by at least one site: {}",
        r.render()
    );
    assert!(
        r.pass_rejects,
        "the walk owns this axis today, so it must be one of the sites that spoke: {}",
        r.render()
    );
}

/// A loop-body move is refused by the walk. The gate reads the *lowered* artifact,
/// which for a refused program the CLI never builds — so this cell records that
/// the gate has no opinion on programs the walk stopped, and that this is the
/// shape of the "two authorities, one always masked" problem.
#[test]
fn sd2_03_the_gate_has_no_opinion_on_programs_the_walk_stopped() {
    let r = case("move_in_loop", MOVE_IN_LOOP);
    assert!(r.pass_rejects, "{}", r.render());
    eprintln!(
        "[sd2_03] walk refused; downstream saw: lower={} nll={} borrow={} gate={}",
        r.lower_errors, r.nll_errors, r.borrow_findings, r.gate
    );
    assert!(
        r.refused(),
        "loop-body move must not be accepted anywhere: {}",
        r.render()
    );
}

/// The IDE surface is a *fourth* reader: `lsp::lint::analyze` runs the walk and
/// nothing below it. A program the walk refuses must be visible there; a program
/// only a MIR site refuses cannot be, which is the divergence this stage has to
/// adjudicate.
#[test]
fn sd2_04_the_ide_reports_what_the_walk_reports_and_nothing_more_or_less() {
    let clean = shahin::lsp::lint::analyze(CLEAN, "file:///sd2_clean.sha");
    eprintln!(
        "[sd2_04] clean ide diags={}",
        clean
            .iter()
            .map(|d| format!("{:?}@{}", d.code, d.message))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let moved = shahin::lsp::lint::analyze(USE_AFTER_MOVE, "file:///sd2_move.sha");
    eprintln!(
        "[sd2_04] use-after-move ide diags={}",
        moved
            .iter()
            .map(|d| format!("{:?}@{}", d.code, d.message))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    assert!(
        !moved.is_empty(),
        "the walk refuses a double move, so the IDE must show it (rule 7: no IDE-only verdict)"
    );
}

/// The terminal authority never under-reports: for every program that reached
/// the gate, if any site refused it the gate refused it too. This is the
/// measured reason the gate — not the AST walk — is the candidate for the one
/// ownership authority: its input is the artifact the backend consumes, and it
/// subsumes every earlier refusal on the corpus.
///
/// The converse is deliberately *not* claimed: the gate refusing while the walk
/// accepts is exactly what `sd2_06` shows, and it is why the walk alone cannot
/// be the authority either.
#[test]
#[ignore]
fn sd2_06_no_site_refuses_a_program_the_terminal_authority_accepts() {
    let mut reached = 0usize;
    let mut orphans = Vec::new();
    for path in all_sha_files() {
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let label = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|p| {
                format!(
                    "{}-{}",
                    p.to_string_lossy(),
                    path.file_stem().unwrap().to_string_lossy()
                )
            })
            .unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
        let Some(r) = route(&label, &source) else {
            continue;
        };
        if r.gate == "NoMIR" {
            continue;
        }
        reached += 1;
        if r.orphan() {
            orphans.push(r.render());
        }
    }
    for o in &orphans {
        eprintln!("[sd2_06][orphan] {}", o);
    }
    eprintln!(
        "[sd2_06] gate-ruled={} orphan-refusals={}",
        reached,
        orphans.len()
    );
    assert!(reached > 0, "no corpus program reached the gate");
    assert!(
        orphans.is_empty(),
        "a site refused {} program(s) the gate accepted: the terminal authority is not terminal",
        orphans.len()
    );
}

/// STAGE-3 RESTATEMENT (`AO-NLL-PARAM-STORAGE-01`, 2026-11-05). This witness has
/// been reinterpreted twice, and the second reading was the wrong one: the walk
/// and the gate did agree on `compiler/lexer_state.sha`, but they agreed on a
/// refusal that came from the gate's NLL coverage rule counting parameters as
/// undeclared storage. The program borrows `&س` parameters inside their own
/// functions, so every such function became an evidence gap and the gate said
/// `Unavailable`. That is the class the decree calls out: refusing a program is
/// not compiler success — the refusal itself was the bug.
///
/// Measured after the repair: walk accept (0 diagnostics), 5 MIR functions
/// lowered, 0 NLL findings, 0 borrow conflicts, gate Accept, IDE silent. So the
/// cell now pins the *accepting* end-to-end chain — configured and unconfigured
/// walks agree, the gate agrees, and lowering still happens. A regression to
/// `Unavailable` (or to the old marker-only coverage rule) fails here with the
/// route rendered, which is exactly the tripwire this witness is for.
/// (Originally `sd2_07_the_configured_walk_refuses_where_the_terminal_authority_refuses`;
/// renamed when the refusal it pinned turned out to be the gate's false
/// evidence gap. The old name is kept here so the stage-2 record still resolves.)
#[test]
fn sd2_07_the_lexer_state_witness_is_accepted_end_to_end_on_every_surface() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lexer_state.sha");
    let source = std::fs::read_to_string(&path).expect("corpus program missing");
    let r = route("lexer_state", &source).expect("lexer_state must analyze");
    eprintln!("{}", r.render());
    assert!(
        !r.spans_split(),
        "the configured and unconfigured walks must not disagree about this program: {}",
        r.render()
    );
    assert!(
        !r.pass_with_spans_rejects && r.pass_with_spans_diags == 0,
        "borrowing a parameter inside its own function is not an ownership finding; \
         a refusal here means the NLL coverage rule stopped counting parameters as \
         declared storage (AO-NLL-PARAM-STORAGE-01): {}",
        r.render()
    );
    assert_eq!(
        r.gate,
        "Accept",
        "the terminal authority must accept what the walk accepts: {}",
        r.render()
    );
    assert!(
        r.mir_functions > 0,
        "an accepted program must still reach lowering: {}",
        r.render()
    );
}

/// The editor's ownership authority, attributed by measurement rather than by
/// assumption — twice.
///
/// First correction: the original cell concluded the editor's
/// `E-BORROW-CONFLICT` must come from the legacy `SemanticAnalyzer` mirror,
/// because the unified walk "was silent". That inference was an artifact of this
/// instrument running the walk without a span table. Re-measured in the editor's
/// configuration, the walk spoke, and the message template is the arena
/// channel's renderer (`src/lsp/lint.rs:365`), which exists nowhere else.
///
/// Second correction (stage 3, `AO-NLL-PARAM-STORAGE-01`): the findings the walk
/// produced on `compiler/lexer_state.sha` were the gate's false NLL evidence gap,
/// not real borrow conflicts. With parameters counted as declared storage the
/// program is accepted and the editor is silent about it. The identity contract
/// is therefore split in two, so it is never vacuous:
///
///  * on `lexer_state` the editor must show exactly what the walk shows — zero
///    borrow findings — i.e. it must not invent one where the chain accepts;
///  * on a program with a real double-mutable borrow the walk rejects with N
///    findings and the editor must show exactly N. Same count, same source.
///
/// Rule 7 (no IDE-held semantic authority) holds on both halves. The editor
/// still sees only site 1, which is a *coverage* gap (#89), not a competing
/// authority.
#[test]
fn sd2_08_the_editors_borrow_finding_is_rendered_from_the_unified_walk() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("compiler/lexer_state.sha");
    let source = std::fs::read_to_string(&path).expect("corpus program missing");
    let r = route("lexer_state_ide", &source).expect("lexer_state must analyze");
    let diags = shahin::lsp::lint::analyze(&source, "file:///lexer_state.sha");
    eprintln!("[sd2_08] {}", r.render());
    for d in &diags {
        eprintln!("[sd2_08][ide] {:?} {:?}", d.code, d.range);
    }
    let borrow_findings: Vec<_> = diags
        .iter()
        .filter(|d| d.code.as_deref() == Some("E-BORROW-CONFLICT"))
        .collect();
    assert_eq!(
        borrow_findings.len(),
        r.pass_with_spans_diags,
        "the editor reports {} borrow findings while the walk it derives them from \
         produced {}; a difference means a second ownership channel is still \
         speaking in the tooling surface (or the walk regressed and the editor \
         kept the old answer): {}",
        borrow_findings.len(),
        r.pass_with_spans_diags,
        r.render()
    );

    // Non-vacuity half: a real double mutable borrow, the same shape the arena
    // borrow-check cells use. The editor must mirror the walk's finding count.
    let conflict =
        "دالة foo() {\n    متغير ن = 100\n    متغير ر1 = &متحرك ن\n    متغير ر2 = &متحرك ن\n}\n";
    let rc = route("double_mut_borrow_ide", conflict).expect("conflict program must analyze");
    let conflict_diags = shahin::lsp::lint::analyze(conflict, "file:///double_mut_borrow.sha");
    eprintln!("[sd2_08][conflict] {}", rc.render());
    for d in &conflict_diags {
        eprintln!("[sd2_08][conflict][ide] {:?} {:?}", d.code, d.range);
    }
    let conflict_findings = conflict_diags
        .iter()
        .filter(|d| d.code.as_deref() == Some("E-BORROW-CONFLICT"))
        .count();
    assert!(
        rc.pass_with_spans_rejects && rc.pass_with_spans_diags >= 1,
        "the walk must refuse a double mutable borrow, otherwise this half pins \
         nothing: {}",
        rc.render()
    );
    assert_eq!(
        conflict_findings,
        rc.pass_with_spans_diags,
        "the editor must show exactly the walk's {} borrow finding(s), not {}: {}",
        rc.pass_with_spans_diags,
        conflict_findings,
        rc.render()
    );
}

/// The shipping route must configure the ownership walk the way the other surfaces
/// do, and that is a *source-level* property: the table only carries information if
/// the tree was converted with a real position resolver. Pinned directly so the
/// split this stage closed cannot be reintroduced quietly by a refactor.
#[test]
fn sd2_10_the_shipping_route_configures_the_walk_like_every_other_surface() {
    let main = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs"))
        .expect("src/main.rs missing");
    let start = main
        .find("if use_arena")
        .expect("the arena route is gone from src/main.rs");
    let walk = main[start..]
        .find("ownership.run(&arena, root, symbol_strings")
        .expect("the arena ownership walk is gone from src/main.rs");
    let route = &main[start..start + walk];
    assert!(
        route.contains("convert_program_with_resolver"),
        "AO-SPAN-SINGLE-SOURCE-01 regressed: the arena route converts through \
         `convert_program` (`NullResolver`), which makes every node span a dummy and \
         silently turns the ownership walk into a second, weaker decision source"
    );
    assert!(
        route.contains("ownership.set_spans("),
        "AO-OWNERSHIP-SINGLE-CONFIG-01 regressed: the arena route runs the walk \
         without a span table while `src/lsp/lint.rs:188` and \
         `src/ownership_guard.rs:82` run it with one"
    );
}

/// One engine, one configuration, proven across the surfaces rather than asserted
/// inside one process.
///
/// For every corpus program the *real compiler binary* is asked for the ownership
/// walk's verdict (`--arena --stop-after mir`, which prints the
/// `[SH-UNI-WALK] verdict=…` oracle before anything below the walk can speak) and
/// compared with the in-process walk run in the same configuration. This is the
/// shape the earlier measurement could never take: the CLI pipeline halts at the
/// first refusing site, so "the CLI and the editor disagree about the walk" was
/// unobservable from inside the CLI. Programs that stop before the walk (parse or
/// semantic refusal) print no oracle and are skipped.
///
/// Ignored by default: it spawns the compiler once per corpus program.
#[test]
#[ignore]
fn sd2_09_the_walk_must_answer_identically_wherever_it_is_called_from() {
    let bin = env!("CARGO_BIN_EXE_shahin");
    let mut split = Vec::new();
    let mut compared = 0usize;
    let mut no_oracle = 0usize;
    for path in all_sha_files() {
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let label = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|p| {
                format!(
                    "{}-{}",
                    p.to_string_lossy(),
                    path.file_stem().unwrap().to_string_lossy()
                )
            })
            .unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
        let Some(r) = route(&label, &source) else {
            continue;
        };
        let Ok(out) = std::process::Command::new(bin)
            .arg(&path)
            .args(["--arena", "--stop-after", "mir"])
            .output()
        else {
            continue;
        };
        let stderr = String::from_utf8_lossy(&out.stderr);
        let cli = stderr
            .lines()
            .find_map(|l| l.strip_prefix("[SH-UNI-WALK] verdict="))
            .map(|rest| rest.split(' ').next().unwrap_or(""));
        let Some(cli) = cli else {
            no_oracle += 1;
            continue;
        };
        compared += 1;
        let walk = if r.pass_with_spans_rejects {
            "reject"
        } else {
            "accept"
        };
        if walk != cli {
            split.push(format!("{}: binary={} harness={}", r.label, cli, walk));
        }
    }
    for s in &split {
        eprintln!("[sd2_09][split] {s}");
    }
    eprintln!(
        "[sd2_09] compared={} no-oracle(stopped before the walk)={} cross-surface-splits={}",
        compared,
        no_oracle,
        split.len()
    );
    assert!(
        compared > 0,
        "no corpus program reached the walk in the binary"
    );
    assert!(
        split.is_empty(),
        "the walk answered differently in the shipping binary and in-process for {} \
         program(s) — one engine must have one configuration everywhere",
        split.len()
    );
}

/// `tests/ast_100/` through all five sites, counting how many are refused by
/// more than one, and how many are refused by a MIR site while the walk stays
/// silent — the second-authority shape the CLI sweep cannot observe.
///
/// Ignored by default: it compiles the corpus five times over.
#[test]
#[ignore]
fn sd2_05_corpus_triangulation_counts_programs_decided_more_than_once() {
    let files = all_sha_files();
    assert!(
        !files.is_empty(),
        "no corpus files under the configured roots"
    );
    let mut analyzed = 0usize;
    let mut multi = Vec::new();
    let mut mir_only = Vec::new();
    let mut gate_rejects = Vec::new();
    let mut rows: Vec<Route> = Vec::new();
    for path in &files {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        let label = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|p| {
                format!(
                    "{}-{}",
                    p.to_string_lossy(),
                    path.file_stem().unwrap().to_string_lossy()
                )
            })
            .unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
        let Some(r) = route(&label, &source) else {
            continue;
        };
        analyzed += 1;
        let spokes = r.spokes();
        if spokes.len() > 1 {
            multi.push((r.label.clone(), spokes.join("+")));
        }
        if !r.pass_with_spans_rejects && (r.nll_errors > 0 || r.borrow_findings > 0) {
            mir_only.push((r.label.clone(), r.render()));
        }
        if r.gate == "Reject" {
            gate_rejects.push((r.label.clone(), spokes.join("+")));
        }
        rows.push(r.clone());
    }
    for row in &rows {
        eprintln!("{}", row.render());
    }
    eprintln!(
        "[sd2_05] analyzed={} refused-by-2+={} mir-site-without-walk={} gate-rejects={}",
        analyzed,
        multi.len(),
        mir_only.len(),
        gate_rejects.len()
    );
    // The cross-tabulation that the CLI cannot produce: with a first-halt-wins
    // pipeline, "the walk refuses and the gate accepts" is invisible. Counting it
    // is the whole point of running both sites on the same program.
    let (mut w_g, mut w_a, mut s_g, mut s_a) = (0usize, 0usize, 0usize, 0usize);
    for r in &rows {
        match (r.pass_with_spans_rejects, r.gate) {
            (true, "Reject" | "Unavailable") => w_g += 1,
            (true, _) => w_a += 1,
            (false, "Reject" | "Unavailable") => s_g += 1,
            (false, _) => s_a += 1,
        }
    }
    eprintln!(
        "[sd2_05][crosstab] walk+gate-refuse={} walk-refuse-but-gate-accept={} mir-refuse-but-walk-silent={} both-accept={}",
        w_g, w_a, s_g, s_a
    );
    for (label, v) in &multi {
        eprintln!("[sd2_05][multi] {} -> {}", label, v);
    }
    for (label, r) in &mir_only {
        eprintln!("[sd2_05][mir-only] {} -> {}", label, r);
    }
    // The lowering refusals, deduplicated: a lowering error that reads like an
    // ownership refusal means the lowering is a second authority on an axis the
    // walk already owns; a capability gap is a different class of problem.
    let mut kinds: HashMap<String, usize> = HashMap::new();
    for r in &rows {
        for m in &r.lower_msgs {
            *kinds.entry(m.clone()).or_insert(0) += 1;
        }
    }
    let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (msg, n) in &kinds {
        eprintln!("[sd2_05][lower] {}x {}", n, msg);
    }
    assert!(analyzed > 0, "corpus triangulation analyzed nothing");
}
