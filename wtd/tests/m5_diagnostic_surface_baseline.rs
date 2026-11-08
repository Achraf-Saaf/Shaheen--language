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
//   restated to the new measured surface (same row counts, 0 positions).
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
fn analysis_coded(log: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for (i, line) in log.lines().enumerate() {
        if is_section_header(line) && line.contains("MIR") {
            break;
        }
        if !(line.starts_with("[error") || line.starts_with("[warn")) {
            continue;
        }
        let mut pos = None;
        for j in (i + 1).min(log.lines().count())..(i + 6) {
            let next = log.lines().nth(j).unwrap_or("");
            if next.trim_start().starts_with("--> ") {
                pos = Some(next.trim().to_string());
                break;
            }
        }
        out.push((line.to_string(), pos));
    }
    out
}

/// The arena route prints zero `[error`/`[warn` lines and zero `-->` lines anywhere;
/// its analysis facts are the bullets under the `(Arena)` header, up to the next
/// header, minus the gate obligations printed as `  - [OGA-…]`.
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

// ── (1) the adopted route carries no diagnostic identity anywhere in its surface ──

#[test]
fn arena_surface_prints_no_coded_diagnostic_and_no_position() {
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
        assert!(
            positions.is_empty(),
            "MEASURED BASELINE (§3, position axis): the arena analysis surface prints \
             0 of 193 `-->` positions ({program})"
        );
    }
}

// ── (2) the count axis: arena reports fewer analysis facts than legacy, in text ───

#[test]
fn arena_analysis_rows_are_fewer_and_uncoded_where_legacy_codes_them() {
    // ast_printer: arena 5 rows, legacy 33 coded rows (16 distinct texts, §1/§6-ط).
    let arena = surface("compiler/ast_printer.sha", true);
    let legacy = surface("compiler/ast_printer.sha", false);
    let a = arena_analysis_bullets(&arena);
    let l = analysis_coded(&legacy);
    assert_eq!(
        a.len(),
        5,
        "MEASURED BASELINE (§2): arena analysis rows for ast_printer"
    );
    assert_eq!(l.len(), 33, "MEASURED BASELINE (§2): legacy analysis rows");
    assert!(
        a.iter().all(|m| !m.starts_with("[error")),
        "arena bullets are never coded rows"
    );
    // lexer: arena 111 rows / 2 distinct texts, legacy 245 rows / 82 distinct texts.
    let arena = surface("compiler/lexer.sha", true);
    let legacy = surface("compiler/lexer.sha", false);
    let a = arena_analysis_bullets(&arena);
    let l = analysis_coded(&legacy);
    assert_eq!(a.len(), 111, "MEASURED BASELINE (§2): arena lexer analysis rows");
    assert_eq!(l.len(), 245, "MEASURED BASELINE (§2): legacy lexer analysis rows");
    assert_eq!(
        a.iter().collect::<HashSet<&String>>().len(),
        2,
        "the arena list repeats two messages (مفرده ×85, تقدم_الحاله ×26) — rows are \
         use-sites, not declarations"
    );
    assert_eq!(
        l.iter()
            .map(|(c, _)| coded_text(c).to_string())
            .collect::<HashSet<String>>()
            .len(),
        82,
        "legacy's 245 rows are 82 distinct texts"
    );
}

// ── (3) legacy codes everything — and, since #147, prints NO position at all ──────

// RESTATED 07-11-2026 (AO-SEMANTIC-FABRICATED-SPAN-01 §3.5, task #147). The old
// pin — "427/427 rows carry `--> file:line:1`" — pinned the FORBIDDEN fabrication:
// the `add_error` root invented `Span::new(current_line, 1)` whenever a site
// passed None, and `current_line` is false inside function bodies, so the column
// was 1 by construction everywhere. With the root fabrication removed those rows
// report honest absence. Measured fresh on this binary (m5post.awk over
// .temp/slice147/m5post_<program>.log): self_host 11 rows (E20004×9, E30010×2),
// lexer 245 (E20001×85, E20004×134, E30010×26), ast_printer 33 (E20004×31,
// E30010×2) — counts identical to the old take, positions 0/11, 0/245, 0/33.
// A `-->` may now appear only where a site passes a REAL node span (the two
// E30012 infix sites, via the injected SourceManager) — none of these programs
// fires one. If this fails because positions reappear at column 1, the
// fabrication is back; a real-node `-->` at an arbitrary column is the goal
// state and this cell must then be restated again with its witness.
#[test]
fn legacy_analysis_rows_are_coded_with_no_position_after_the_span_fabrication_was_removed() {
    for program in [
        "compiler/self_host.sha",
        "compiler/lexer.sha",
        "compiler/ast_printer.sha",
    ] {
        let log = surface(program, false);
        let rows = analysis_coded(&log);
        assert!(!rows.is_empty(), "{program}: legacy codes its analysis facts");
        let with_pos: Vec<&String> = rows
            .iter()
            .filter_map(|(_, pos)| pos.as_ref())
            .collect();
        assert!(
            with_pos.is_empty(),
            "AO-SEMANTIC-FABRICATED-SPAN-01: coded rows must not print a position \
             unless a site passed a real node span (measured 0 of {n} for {program}): {with_pos:?}",
            n = rows.len()
        );
    }
}

// ── (4) whole diagnostic families are missing from the adopted route ─────────────

#[test]
fn field_access_family_is_a_legacy_fact_the_arena_never_reports() {
    const NEEDLE: &str = "لا يمكن الوصول لحقل";
    // ast_printer: legacy 28 coded rows (53 in its own unit lists), arena 0.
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
    assert_eq!(l, 28, "legacy codes 28 of this family for ast_printer");
    assert_eq!(u, 53, "and names 53 of them in its per-unit lists");
    // lexer: 129 rows on both legacy views, 0 in arena.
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
    assert_eq!(l, 129, "legacy lexer codes 129 field-access rows");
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
            lost.len() > 90,
            "MEASURED BASELINE (§6/ط): {program} — legacy's own aggregate omits 95/96 \
             distinct facts its unit lists name; if this drops below the pin, the legacy \
             reporting gap moved and M5's §4 gap must be re-measured, not assumed: {lost:?}"
        );
    }
}
