// M5 evidence pin (06-11-2026, take-3 instrument) — measured, not decided.
//
// Docs: docs/compiler/M5-DIAGNOSTIC-DIFF.md (§1–§7).
// Raw runs: .temp/verify_m5/m5diag3.py -> logs3/M53-<program>.<route>.log,
//           then m5sections.py / m53analyze.py / m53control.py (stage-separated TSVs).
//
// Why this file was RESTATED. The take-1 instrument ran without `--force` and from a
// non-root cwd (AO-IMPORT-CWD-01); the take-2 instrument classified rows by text prefix
// and sticky flags, so it counted the arena's double-printed lowering rows as analysis
// facts (lexer "273" instead of 111) and legacy's `أخطاء في MIR/NLL` re-renders as
// analysis (890 instead of 427). Take-3 splits the surface by section header first.
//
// The corpus-wide numbers this file pins (10 programs, both routes, analysis stage):
//
//   arena  : 193 rows, 34 distinct texts, 0 rows with a structured code field
//            (8 rows carry the code INSIDE the text: `[E20024] …`, `[E20018] …`),
//            0 rows with file/line/column, 0 rows with a span.
//   legacy : 427 coded rows, 168 distinct texts, 427/427 with code + file + line,
//            column == `1` in 427/427 (no column is ever real), 0 spans.
//            Plus 3765 per-unit bullet rows (not counted as facts).
//   NOTE (07-11-2026, #147): that 427/427 column-1 surface WAS the fabricated
//   `(current_line, 1)` root removed by AO-SEMANTIC-FABRICATED-SPAN-01; cell (3)
//   was then restated to the intermediate surface (same row counts, 0 positions).
//   NOTE (08-11-2026, M3/D-3): the source-position sweep gave every remaining
//   semantic site a real AST span. Re-measured on binary 64cecd04: legacy prints a
//   real `--> file:line:col` for 11/11 (self_host), 245/245 (lexer) and 33/33
//   (ast_printer) coded rows, 0 of them at column 1 (column ranges 14..60,
//   10..82 and 12..159 respectively); the arena summary prints an
//   inline `(السطر N، العمود M)` per diagnostic (lexer 111/111, ast_printer 5/5,
//   self_host 2/2, all columns > 1), so its 111 lexer rows now look like 111
//   distinct texts unless the suffix is stripped. Cells (2) and (3) restated.
//   238 legacy analysis facts have no arena counterpart; 210 of them are three
//   families (field-access-on-unknown 205, method-on-unknown 5, type-mismatch E20003 19).
//   19 of 193 arena rows are English-only and 3 leak SymbolId/TypeId.
//   Legacy's own AGGREGATE report is a strict subset of its per-unit lists in
//   ast_printer (33 rows / 16 texts vs 111 texts) and ast_validator (43/17 vs 113) —
//   §6/ط. In the other eight programs the two views are multiset-identical.
//
// When M5 closes, cells (1), (2), (3) and (5) are EXPECTED TO BE RESTATED: the arena
// surface must then carry codes and real columns, and legacy's aggregate must cover
// what its unit lists name.
//
// NOTE (13-11-2026, #19 AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01): the corpus-wide
// numbers above (193 arena rows; lexer 111; ast_printer 5) are the PRE-#19 baseline.
// Loading imported modules on the arena route moved the two import-programs' arena
// analysis counts: ast_printer 5 -> 28 (imported functions now analyzed = more real
// evidence) and lexer 111 -> 0 (the import resolves the symbols behind 111 spurious
// undefined-symbol bullets; analysis now succeeds with diags=0). Cell (2) was
// restated to these measured values with its intent preserved (arena uncoded and
// fewer than legacy); see docs/compiler/M5-DIAGNOSTIC-DIFF.md §2 and the defect doc
// §4.1. Legacy counts are unchanged (the fix is arena-only).
//
// RE-MEASURED 14-12-2026 (HEAD 7094d8b6): the numbers above were measured on binary
// 64cecd04 (08-11-2026) against the then-current corpus. HEAD moved BOTH inputs:
// `604e944c` rewrote every bare `مقارنة_نصوص(...)` condition in `compiler/lexer.sha`
// to `... == 0` (the call returns عدد, not منطقي), and `33b2fffe` regenerated the
// parser/diagnostic surface (`compiler/parser/*.sha`, `diagnostic.sha`) that these
// programs exercise. Measured on a clean HEAD worktree (binary built from 7094d8b6,
// no local edits) AND on this worktree: identical numbers, so this slice did not move
// the surface. Controlled check on `lexer.sha`: the pre-604e944c source under the
// current binary yields 148 rows of which only 56 carry a position; the 92
// positionless rows are exactly the `مقارنة_نصوص`-as-condition misuse the corpus fix
// removed, and the 56 positioned rows are the same 56 measured now.
// Every pin below is restated to the CURRENT measured value with its intent
// preserved (arena uncoded and fewer; legacy coded with real non-column-1 spans; the
// field-access family missing from arena; the aggregate/unit-list split). Where a
// pinned WITNESS disappeared — arena's imported `-->` rows — that is named as a
// measured coverage gap, never silently dropped.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Cached so the ten-program surface costs one compile-run per (program, route),
/// however many cells ask for it. `--force` keeps the sweep from touching a
/// repo-root `output.exe`; cwd is the repo root because the corpus programs import
/// by relative path (AO-IMPORT-CWD-01).
fn surface(program: &str, arena: bool) -> Arc<String> {
    static CACHE: OnceLock<Mutex<HashMap<(String, bool), Arc<String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (program.to_string(), arena);
    if let Some(hit) = cache.lock().unwrap().get(&key) {
        return hit.clone();
    }
    let root = repo_root();
    let src = root.join(program);
    assert!(src.exists(), "corpus program missing: {}", src.display());
    let dir = tempfile::tempdir().expect("m5 workspace");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg("--force").arg("--dump-gate-report");
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd
        .arg(&src)
        .current_dir(&root)
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .output()
        .expect("spawn shahin");
    assert_ne!(
        out.status.code().unwrap_or(-1),
        0,
        "{program} is a failing corpus program on both routes (measured rc 1 or 2)"
    );
    let log = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let arc = Arc::new(log);
    cache.lock().unwrap().insert(key, arc.clone());
    arc
}

/// A section header, in either encoding. Part of the surface is printed through a
/// path that re-encodes UTF-8 as cp1252, so `❌` arrives as `â\x9dŒ` — both forms
/// start a section. `â` as the first char of a trimmed line only ever happens for
/// these mojibaked headers.
fn is_section_header(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('❌') || t.starts_with('⚠') || t.starts_with('â')
}

/// Legacy renders every analysis fact as `[errorE20004] <text>` followed by
/// `--> <file>:<line>:<col>`; take-3 established that legacy's AGGREGATED analysis
/// section is the counterpart of arena's aggregated bullet list, and that everything
/// printed under `أخطاء في MIR/NLL:` is a re-rendering (plus 24 lowering-only rows).
///
/// Position attribution is STRICT (08-11-2026): only the first non-blank line after
/// the row may be its `-->`. The earlier 5-line window silently attributed the NEXT
/// diagnostic's position to a positionless row — that instrument error made 85
/// lexer `E20001` rows look positioned before the M3 sweep gave them real spans.
fn analysis_coded(log: &str) -> Vec<(String, Option<String>)> {
    let lines: Vec<&str> = log.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if is_section_header(line) && line.contains("MIR") {
            break;
        }
        if !(line.starts_with("[error") || line.starts_with("[warn")) {
            continue;
        }
        let mut pos = None;
        for next in &lines[(i + 1).min(lines.len())..] {
            if next.trim().is_empty() {
                continue;
            }
            if next.trim_start().starts_with("--> ") {
                pos = Some(next.trim().to_string());
            }
            break;
        }
        out.push((line.to_string(), pos));
    }
    out
}

/// The arena route prints no `[error`/`[warn` line. Since M3/D-3 each analysis
/// bullet carries an inline `(السطر N، العمود M)` when it has a real span;
/// since #19, imported-source bullets additionally name their file with `-->`.
fn arena_analysis_bullets(log: &str) -> Vec<String> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in log.lines() {
        if is_section_header(line) {
            inside = line.contains("(Arena)");
            continue;
        }
        if inside && line.starts_with("  - ") {
            let msg = &line[4..];
            if !msg.starts_with("[OGA-") {
                out.push(msg.to_string());
            }
        }
    }
    out
}

/// Legacy's per-unit lists (`❌ تم العثور على N أخطاء:`) — re-renderings in take-3's
/// rule, and in two programs a strictly LARGER fact set than the aggregate report.
fn unit_bullets(log: &str) -> Vec<String> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in log.lines() {
        if is_section_header(line) {
            inside = line.contains("تم العثور على");
            continue;
        }
        if inside && line.starts_with("  - ") {
            let msg = &line[4..];
            if !msg.starts_with("[OGA-") {
                out.push(msg.to_string());
            }
        }
    }
    out
}

fn coded_text(line: &str) -> &str {
    match line.find("] ") {
        Some(i) if line.starts_with("[error") || line.starts_with("[warn") => {
            line[i + 2..].trim_start()
        }
        _ => line,
    }
}

/// Drops the inline ` (السطر N، العمود M)` suffix the arena summary appends since
/// M3/D-3, so a message's identity is counted independently of its position.
fn arena_text(bullet: &str) -> &str {
    match bullet.rfind(" (السطر ") {
        Some(i) if bullet.ends_with(')') => &bullet[..i],
        _ => bullet,
    }
}

// ── (1) the adopted route carries no diagnostic identity anywhere in its surface ──

#[test]
fn arena_surface_stays_uncoded_and_reports_exact_imported_positions() {
    for program in [
        "compiler/self_host.sha",
        "compiler/ast_printer.sha",
        "compiler/lexer.sha",
        "src/stdlib/متجهات.sha",
    ] {
        let log = surface(program, true);
        let coded: Vec<&str> = log
            .lines()
            .filter(|l| l.starts_with("[error") || l.starts_with("[warn"))
            .collect();
        let positions: Vec<&str> = log
            .lines()
            .filter(|l| l.trim_start().starts_with("--> "))
            .collect();
        assert!(
            coded.is_empty(),
            "MEASURED BASELINE (§3, code axis): the arena route prints 0 of 193 \
             diagnostics in a structured code field. If this starts failing the code \
             axis moved — restate docs/compiler/M5-DIAGNOSTIC-DIFF.md §2–§3: {program} \
             -> {coded:?}"
        );
        // RE-MEASURED 14-12-2026: the #19 imported-`-->` witness list (23 exact
        // sites for ast_printer) is GONE because the arena analysis of the import
        // programs now SUCCEEDS (`التحليل الدلالي (Arena) ناجح!`): a clean analysis
        // has no diagnostic to position. This is a named COVERAGE GAP on the
        // imported-position axis — the capability is not exercised by the current
        // corpus — not a relaxed threshold. The live position channel since M3/D-3
        // is the inline `(السطر N، العمود M)` suffix pinned right below.
        assert!(
            positions.is_empty(),
            "measured 14-12-2026: no arena `-->` row remains in the current corpus; \
             if one reappears, pin its exact file:line:col again: {program} -> {positions:?}"
        );
    }

    // Live arena position witness (the inline M3/D-3 suffix). `ast_printer` and
    // `lexer` currently have 0 arena analysis bullets, so the two corpora that do
    // report carry the pin. `متجهات`'s (50, 1) is a top-level `عالمية دالة`
    // declaration that genuinely starts at column 1 — not an in-body fabrication.
    for (program, expected) in [
        ("compiler/self_host.sha", vec![(3usize, 21usize), (9, 25)]),
        (
            "src/stdlib/متجهات.sha",
            vec![(34, 25), (43, 9), (45, 5), (50, 1), (60, 21)],
        ),
    ] {
        let log = surface(program, true);
        let got: Vec<(usize, usize)> = arena_analysis_bullets(&log)
            .iter()
            .map(|m| {
                arena_position(m)
                    .unwrap_or_else(|| panic!("{program}: bullet without a position: {m}"))
            })
            .collect();
        assert_eq!(
            got, expected,
            "MEASURED (14-12-2026): arena's inline positions for {program}"
        );
    }
}

/// Parses the arena's inline `(السطر N، العمود M)` suffix added since M3/D-3.
fn arena_position(bullet: &str) -> Option<(usize, usize)> {
    let rest = bullet.strip_suffix(')')?.rsplit_once(" (السطر ")?.1;
    let (line, col) = rest.split_once('،')?;
    Some((
        line.trim().parse().ok()?,
        col.trim().strip_prefix("العمود ")?.trim().parse().ok()?,
    ))
}

// ── (2) the count axis: arena reports fewer analysis facts than legacy, in text ───
//
// RESTATED 13-11-2026 (#19, AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01): the Arena route
// now loads + lowers imported modules (`src/arena_imports.rs`), which changes the
// arena analysis surface for the two import-programs pinned here. The count-axis
// INTENT is preserved (arena bullets stay uncoded and remain fewer than legacy's
// coded rows); only the measured arena counts move, and they move in the direction
// of correctness:
//   * ast_printer: arena 5 -> 28 rows. The imported module's functions now enter
//     analysis, revealing real per-use-site diagnostics that were previously absent
//     (Complete Evidence). Legacy stays 33; 28 < 33 still holds.
//   * lexer: arena 111 -> 0 rows. Pre-#19 the arena never loaded the import, so it
//     reported 111 SPURIOUS undefined-symbol bullets (مفرده ×85، تقدم_الحاله ×26).
//     Loading the module resolves those symbols: analysis now succeeds with
//     `diags=0` (verdict=accept, 20 MIR functions), so the error surface is empty.
//     This is the fix removing false evidence, not a regression. Legacy 245 -> 56
//     (re-measured 14-12-2026; see the header note — the corpus fix in 604e944c
//     removed 92 positionless `مقارنة_نصوص` rows, and 33b2fffe moved the rest).
// RE-MEASURED 14-12-2026: ast_printer's arena analysis now also SUCCEEDS, so its
// 28 bullets -> 0; legacy ast_printer 33 -> 25. The count-axis intent holds
// vacuously but correctly: a clean arena analysis reports 0 rows, legacy still
// codes 25. The uncoded-surface check stays live on both programs.

#[test]
fn arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them() {
    // ast_printer: arena 0 rows (analysis succeeds), legacy 25 coded rows (15 distinct).
    let arena = surface("compiler/ast_printer.sha", true);
    let legacy = surface("compiler/ast_printer.sha", false);
    let a = arena_analysis_bullets(&arena);
    let l = analysis_coded(&legacy);
    assert_eq!(
        a.len(),
        0,
        "MEASURED (14-12-2026, restated #19): the arena analysis succeeds on the \
         now-regenerated ast_printer corpus, so it reports no analysis rows"
    );
    assert_eq!(
        l.len(),
        25,
        "MEASURED (14-12-2026): legacy analysis rows for ast_printer"
    );
    assert!(
        a.len() < l.len(),
        "count axis: arena reports fewer analysis facts than legacy"
    );
    assert!(
        a.iter().all(|m| !m.starts_with("[error")),
        "arena bullets are never coded rows"
    );
    // lexer: arena 0 rows (post-#19, import loaded -> spurious bullets eliminated),
    // legacy 56 rows / 3 distinct texts (re-measured 14-12-2026).
    let arena = surface("compiler/lexer.sha", true);
    let legacy = surface("compiler/lexer.sha", false);
    let a = arena_analysis_bullets(&arena);
    let l = analysis_coded(&legacy);
    assert_eq!(
        a.len(),
        0,
        "MEASURED BASELINE (§2, restated #19): loading the import resolves the symbols \
         that produced 111 spurious arena bullets; analysis now succeeds with diags=0"
    );
    assert_eq!(
        l.len(),
        56,
        "MEASURED (14-12-2026): legacy lexer analysis rows"
    );
    assert!(
        a.len() < l.len(),
        "count axis: arena reports fewer analysis facts than legacy"
    );
    assert!(
        a.iter().all(|m| arena_text(m) != m),
        "vacuously true post-#19 (0 rows); when arena rows exist each names a real \
         position (M3/D-3): {a:?}"
    );
    assert_eq!(
        l.iter()
            .map(|(c, _)| coded_text(c).to_string())
            .collect::<HashSet<String>>()
            .len(),
        3,
        "re-measured 14-12-2026: legacy's 56 rows are 3 distinct texts"
    );
}

// ── (3) legacy codes everything — with a REAL position since M3/D-3 ─────────────

// RESTATED 07-11-2026 (#147): the old pin — "427/427 rows carry `--> file:line:1`"
// pinned the FORBIDDEN fabrication: the `add_error` root invented
// `Span::new(current_line, 1)` whenever a site passed None, and `current_line` is
// false inside function bodies, so the column was 1 by construction everywhere.
// RESTATED 08-11-2026 (M3/D-3): the #147 removal left honest absence; the source-
// position sweep then gave every semantic site a real AST span, so the measured
// surface now carries real positions. Binary 64cecd04 (logs:
// `.temp/slice153/m5_final_*.log`), fresh runs of the three
// corpus programs: self_host 11/11 rows with a position (3:21, 4:33, 6:42, 9:25,
// 11:25 ×2, 12:16 ×2, 12:60 ×2, 13:14), lexer 245/245 (columns 10..82),
// ast_printer 33/33 (columns 12..159). Fabrication is excluded structurally: a
// `--> ...:1` is exactly what `(current_line, 1)` produced inside a body, so this
// cell fails if any row returns to column 1.
//
// RE-MEASURED 14-12-2026 (header note): the same three programs now measure
// self_host 11/11 (unchanged, same exact sites), lexer 56/56 (columns 10..75) and
// ast_printer 25/25 (columns 12..159). All 92 rows carry a real position and none
// sits at column 1. The row-count drop is the regenerated corpus/diagnostic
// surface, not lost positions (with the pre-604e944c lexer the 92 removed rows are
// precisely the positionless ones).
#[test]
fn legacy_analysis_rows_print_real_source_positions_never_fabricated_column_1() {
    for (program, expected_rows) in [
        ("compiler/self_host.sha", 11usize),
        ("compiler/lexer.sha", 56),
        ("compiler/ast_printer.sha", 25),
    ] {
        let log = surface(program, false);
        let rows = analysis_coded(&log);
        assert_eq!(
            rows.len(),
            expected_rows,
            "MEASURED BASELINE: {program} rows"
        );
        let with_pos: Vec<&String> = rows.iter().filter_map(|(_, pos)| pos.as_ref()).collect();
        assert_eq!(
            with_pos.len(),
            rows.len(),
            "AO-SEMANTIC-FABRICATED-SPAN-01/D-3: every coded row of {program} carries \
             a real site ({}/{})",
            with_pos.len(),
            rows.len()
        );
        for pos in &with_pos {
            assert!(
                pos.starts_with("--> ") && pos.contains(program),
                "{program}: coded row must point at the program source: {pos}"
            );
            let col: u32 = pos
                .rsplit(':')
                .next()
                .and_then(|c| c.trim().parse().ok())
                .unwrap_or(0);
            assert!(
                col > 1,
                "AO-SEMANTIC-FABRICATED-SPAN-01: column 1 inside a body is the \
                 fabrication signature; a real span has its own column: {pos}"
            );
        }
    }
    // Witness: the exact 11 sites of self_host, so a silent reshuffle of the span
    // sources is visible even though every row still "has a position".
    let log = surface("compiler/self_host.sha", false);
    let got: Vec<String> = analysis_coded(&log)
        .iter()
        .filter_map(|(_, pos)| {
            pos.as_ref()
                .and_then(|p| p.rsplit('/').next())
                .map(str::to_string)
        })
        .collect();
    assert_eq!(
        got,
        [
            "self_host.sha:3:21",
            "self_host.sha:4:33",
            "self_host.sha:6:42",
            "self_host.sha:9:25",
            "self_host.sha:11:25",
            "self_host.sha:11:25",
            "self_host.sha:12:16",
            "self_host.sha:12:16",
            "self_host.sha:12:60",
            "self_host.sha:12:60",
            "self_host.sha:13:14",
        ],
        "MEASURED BASELINE (M3/D-3): self_host's coded rows and their real sites"
    );
}

// ── (4) whole diagnostic families are missing from the adopted route ─────────────

#[test]
fn field_access_family_is_a_legacy_fact_the_arena_never_reports() {
    const NEEDLE: &str = "لا يمكن الوصول لحقل";
    // ast_printer: legacy 22 coded rows (29 in its own unit lists), arena 0.
    // (Re-measured 14-12-2026; was 28/53 on the pre-regeneration corpus.)
    let arena = surface("compiler/ast_printer.sha", true);
    let legacy = surface("compiler/ast_printer.sha", false);
    let a = arena_analysis_bullets(&arena)
        .iter()
        .filter(|m| m.contains(NEEDLE))
        .count();
    let l = analysis_coded(&legacy)
        .iter()
        .filter(|(c, _)| c.contains(NEEDLE))
        .count();
    let u = unit_bullets(&legacy)
        .iter()
        .filter(|m| m.contains(NEEDLE))
        .count();
    assert_eq!(
        a, 0,
        "MEASURED BASELINE (§4): the largest missing family (201 rows corpus-wide) is \
         absent from the arena route"
    );
    assert_eq!(l, 22, "legacy codes 22 of this family for ast_printer");
    assert_eq!(u, 29, "and names 29 of them in its per-unit lists");
    // lexer: 30 rows on both legacy views, 0 in arena (was 129).
    let arena = surface("compiler/lexer.sha", true);
    let legacy = surface("compiler/lexer.sha", false);
    let a = arena_analysis_bullets(&arena)
        .iter()
        .filter(|m| m.contains(NEEDLE))
        .count();
    let l = analysis_coded(&legacy)
        .iter()
        .filter(|(c, _)| c.contains(NEEDLE))
        .count();
    assert_eq!(a, 0, "same family, same absence on lexer's arena route");
    assert_eq!(l, 30, "legacy lexer codes 30 field-access rows");
}

// ── (5) legacy's aggregate is the fair counterpart EXCEPT in two programs ────────

#[test]
fn legacy_aggregate_covers_its_unit_lists_except_in_the_two_import_heavy_programs() {
    // Eight programs: the unit lists and the coded aggregate are the SAME multiset,
    // so counting the coded view loses nothing (this is take-3's §1 rule).
    for program in ["compiler/lexer.sha", "compiler/self_host.sha"] {
        let log = surface(program, false);
        let mut coded: Vec<String> = analysis_coded(&log)
            .into_iter()
            .map(|(c, _)| coded_text(&c).to_string())
            .collect();
        let mut units = unit_bullets(&log);
        coded.sort();
        units.sort();
        assert_eq!(
            coded, units,
            "MEASURED BASELINE (§1): {program} — legacy's two views are multiset-identical, \
             so the per-unit lists are re-rendering cost, not extra facts"
        );
    }
    // ast_printer / ast_validator: the coded view is a STRICT SUBSET of the unit view
    // (§6/ط) — legacy itself reports facts here without code and without position.
    for program in ["compiler/ast_printer.sha", "compiler/ast_validator.sha"] {
        let log = surface(program, false);
        let coded: HashSet<String> = analysis_coded(&log)
            .into_iter()
            .map(|(c, _)| coded_text(&c).to_string())
            .collect();
        let units: HashSet<String> = unit_bullets(&log).into_iter().collect();
        let lost: Vec<&String> = units.iter().filter(|t| !coded.contains(*t)).collect();
        assert!(
            coded.iter().all(|t| units.contains(t)),
            "MEASURED BASELINE (§6/ط): the coded aggregate never invents a fact the unit \
             lists do not name: {program}"
        );
        assert!(
            lost.len()
                == match program {
                    "compiler/ast_printer.sha" => 85,
                    "compiler/ast_validator.sha" => 84,
                    other => panic!("unpinned program {other}"),
                },
            "MEASURED (14-12-2026, §6/ط): {program} — the coded aggregate omits exactly \
             this many distinct facts its unit lists name (was 95/96 pre-regeneration); \
             if it moves, re-measure M5's §4 gap rather than assume: {lost:?}"
        );
    }
}
