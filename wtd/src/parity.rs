//! # Semantic Parity Report
//!
//! Measures the Arena-vs-Legacy semantic gap on a source program (default:
//! `compiler/combined_self_host.sha`). This is the objective driver for the
//! legacy → Arena migration: every arena diagnostic is a Contract Violation
//! that must be classified into a root cause and driven to zero.
//!
//! Two baselines are measured (apples-to-apples per baseline):
//!  - `raw`: both pipelines analyze the source as-is — this is what the real
//!    compiler binary does (`load_stdlib` does NOT concatenate the stdlib
//!    source; legacy knows compiler builtins from `semantic::builtins`).
//!  - `+stdlib-header`: the stdlib header text is prepended (a remediation
//!    path: if arena is fed the extern declarations, the gap narrows).
//!
//! Root causes classified (initial measurement, 2026-08-06):
//!  - RC1: Arena lacks the compiler-internal builtin registry (the legacy
//!    `src/semantic/builtins.rs` list: ربط_نصوص, مصفوفه_جديده, هل_نهايه_بيان…).
//!    Category A-Registration. FIXED: shared `src/builtin_registry.rs`.
//!  - RC2: `'+'` is rejected on `Str` operands (legacy accepts). Category
//!    C-TypeResolution. FIXED (2026-08-07): spec/03_operators.md signed —
//!    `Str + Str -> Str` concat, numeric + numeric -> number, any other
//!    operand pair = Compile Error (no implicit conversions). Aligned in both
//!    pipelines: src/semantic_arena.rs + src/semantic/mod.rs.
//!  - RC3: undefined names not in legacy builtins — forward references
//!    (calls before definition, e.g. تحليل_تعبير defined @1701, called @1541).
//!    Category B-NameResolution. FIXED: `SemanticArena::pre_register_functions`
//!    (two-pass registration: Pass 1 symbols, Pass 2 bodies).
//!  - RC4: residual type mismatches (Str vs Number / struct).

use std::collections::BTreeMap;
use std::path::Path;

use crate::certification::{run_arena_pipeline, run_old_pipeline};
use crate::semantic::builtins::{builtin_ownership_signatures, builtin_return_type_name};

/// Initial parity baseline (raw production behavior), measured 2026-08-06
/// before any root-cause work. The progress table compares every report
/// against this to track RC1→RC4 reduction to zero.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ParityBaseline {
    pub date: String,
    pub rc1: usize,
    pub rc2: usize,
    pub rc3: usize,
    pub rc4: usize,
    pub overall: usize,
}

pub fn baseline_2026_08_06() -> ParityBaseline {
    ParityBaseline {
        date: "2026-08-06".to_string(),
        rc1: 276,
        rc2: 134,
        rc3: 30,
        rc4: 9,
        overall: 449,
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ParityBucket {
    pub root_cause: String,
    pub category: String,
    pub count: usize,
    pub sample: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PipelineParity {
    /// `raw` (production behavior) or `+stdlib-header` (remediation).
    pub baseline: String,
    pub legacy_semantic_errors: usize,
    pub arena_semantic_errors: usize,
    pub buckets: Vec<ParityBucket>,
    pub undefined_in_legacy_builtins: BTreeMap<String, usize>,
    pub undefined_unknown: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ParityReport {
    pub date: String,
    pub source: String,
    pub baseline: ParityBaseline,
    pub baselines: Vec<PipelineParity>,
}

/// Is this symbol part of the legacy compiler-internal builtin registry?
fn is_legacy_builtin(name: &str) -> bool {
    builtin_ownership_signatures()
        .iter()
        .any(|(n, _)| *n == name)
        || builtin_return_type_name(name) != "unknown"
}

/// Bucket a set of arena diagnostics by root-cause pattern.
fn bucket_errors(
    errors: &[String],
) -> (
    Vec<ParityBucket>,
    BTreeMap<String, usize>,
    BTreeMap<String, usize>,
) {
    let mut undefined_builtin: BTreeMap<String, usize> = BTreeMap::new();
    let mut undefined_unknown: BTreeMap<String, usize> = BTreeMap::new();
    let mut arith_on_str = 0usize;
    let mut type_mismatch = 0usize;
    let mut arg_count = 0usize;
    let mut other = 0usize;
    let mut mismatch_samples: Vec<String> = Vec::new();
    let mut other_samples: Vec<String> = Vec::new();

    for e in errors {
        if let Some(name) = e.strip_prefix("متغير غير معرّف: ") {
            let name = name.trim().to_string();
            if is_legacy_builtin(&name) {
                *undefined_builtin.entry(name).or_insert(0) += 1;
            } else {
                *undefined_unknown.entry(name).or_insert(0) += 1;
            }
        } else if e.starts_with("العملية '+'")
            || e.starts_with("العملية '-'")
            || e.starts_with("العملية '*'")
            || e.starts_with("العملية '/'")
        {
            arith_on_str += 1;
        } else if e.starts_with("عدم تطابق النوع") {
            type_mismatch += 1;
            mismatch_samples.push(e.clone());
        } else if e.starts_with("عدد المعاملات") {
            arg_count += 1;
        } else {
            other += 1;
            other_samples.push(e.clone());
        }
    }

    let builtin_total: usize = undefined_builtin.values().sum();
    let unknown_total: usize = undefined_unknown.values().sum();

    let mut buckets = Vec::new();
    buckets.push(ParityBucket {
        root_cause: "RC1: arena missing compiler-internal builtin registry".to_string(),
        category: "A-Registration".to_string(),
        count: builtin_total,
        sample: undefined_builtin.keys().cloned().collect(),
    });
    buckets.push(ParityBucket {
        root_cause: "RC3: undefined name, not in legacy builtins (forward ref)".to_string(),
        category: "B-NameResolution".to_string(),
        count: unknown_total,
        sample: undefined_unknown.keys().cloned().collect(),
    });
    buckets.push(ParityBucket {
        root_cause: "RC2: arithmetic operator rejected on Str operand".to_string(),
        category: "C-TypeResolution".to_string(),
        count: arith_on_str,
        sample: Vec::new(),
    });
    buckets.push(ParityBucket {
        root_cause: "type mismatch (Str vs Number / struct)".to_string(),
        category: "C-TypeResolution".to_string(),
        count: type_mismatch,
        sample: mismatch_samples,
    });
    buckets.push(ParityBucket {
        root_cause: "wrong argument count".to_string(),
        category: "C-TypeResolution".to_string(),
        count: arg_count,
        sample: Vec::new(),
    });
    buckets.push(ParityBucket {
        root_cause: "unclassified".to_string(),
        category: "?".to_string(),
        count: other,
        sample: other_samples,
    });
    buckets.retain(|b| b.count > 0);

    (buckets, undefined_builtin, undefined_unknown)
}

fn run_one(source: &str, baseline: &str) -> PipelineParity {
    let legacy = run_old_pipeline(source);
    let arena = run_arena_pipeline(source);
    let (buckets, ub, uu) = bucket_errors(&arena.semantic_errors);
    PipelineParity {
        baseline: baseline.to_string(),
        legacy_semantic_errors: legacy.semantic_errors.len(),
        arena_semantic_errors: arena.semantic_errors.len(),
        buckets,
        undefined_in_legacy_builtins: ub,
        undefined_unknown: uu,
    }
}

/// Run the parity report: raw baseline + stdlib-header baseline.
pub fn run_parity_report(source_path: &Path) -> ParityReport {
    let raw = std::fs::read_to_string(source_path).unwrap_or_default();
    let header = crate::stdlib_loader::get_stdlib_header(None);
    let with_stdlib = format!("{}{}", header, raw);

    ParityReport {
        date: crate::certification_engine::date_stamp(),
        source: source_path.display().to_string(),
        baseline: baseline_2026_08_06(),
        baselines: vec![
            run_one(&raw, "raw (production behavior)"),
            run_one(&with_stdlib, "+stdlib-header (remediation)"),
        ],
    }
}

/// Sum the count of all buckets whose root cause starts with `prefix`.
fn bucket_count<'a>(parity: &'a PipelineParity, prefix: &str) -> usize {
    parity
        .buckets
        .iter()
        .filter(|b| b.root_cause.starts_with(prefix))
        .map(|b| b.count)
        .sum()
}

/// Progress block: root-cause totals on the raw (production) baseline, shown
/// as `baseline → current` against `BASELINE_2026_08_06`.
fn print_progress(report: &ParityReport) {
    let raw = report
        .baselines
        .iter()
        .find(|p| p.baseline.starts_with("raw"))
        .or_else(|| report.baselines.first());
    let Some(raw) = raw else { return };
    let b = &report.baseline;
    let rc1 = bucket_count(raw, "RC1");
    let rc2 = bucket_count(raw, "RC2");
    let rc3 = bucket_count(raw, "RC3");
    let rc4 = bucket_count(raw, "type mismatch");
    let overall = raw.arena_semantic_errors;

    println!();
    println!("  PARITY PROGRESS (raw production baseline, vs {})", b.date);
    println!("  ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~");
    println!("  Root cause                   Baseline  Current");
    println!("  ----------------------------  --------  -------");
    println!(
        "  RC1 builtin registry              {:>5}  {:>7}",
        b.rc1, rc1
    );
    println!(
        "  RC2 '+' on Str                    {:>5}  {:>7}",
        b.rc2, rc2
    );
    println!(
        "  RC3 forward references            {:>5}  {:>7}",
        b.rc3, rc3
    );
    println!(
        "  RC4 type mismatch                 {:>5}  {:>7}",
        b.rc4, rc4
    );
    println!(
        "  OVERALL (arena errors)            {:>5}  {:>7}",
        b.overall, overall
    );
    println!();
}

/// Print the parity report as a baseline matrix + root-cause tables.
pub fn print_parity_report(report: &ParityReport) {
    println!();
    println!("  SHAHIN SEMANTIC PARITY REPORT");
    println!("  =============================");
    println!("  date   : {}", report.date);
    println!("  source : {}", report.source);
    println!();
    print_progress(report);
    println!("  Baseline                       Legacy  Arena   Gap");
    println!("  ------------------------------  ------  ------  ------");
    for p in &report.baselines {
        let gap = p.arena_semantic_errors as i64 - p.legacy_semantic_errors as i64;
        println!(
            "  {:<30}  {:>6}  {:>6}  {:>6}",
            p.baseline, p.legacy_semantic_errors, p.arena_semantic_errors, gap
        );
    }
    for p in &report.baselines {
        if p.buckets.is_empty() {
            continue;
        }
        println!();
        println!("  [{:>31}] arena error breakdown", p.baseline);
        println!("  ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~");
        println!("  Root Cause                                        Category          Errors");
        println!("  -------------------------------------------------  ----------------  ------");
        for b in &p.buckets {
            println!("  {:<49}  {:<16}  {:>6}", b.root_cause, b.category, b.count);
            if !b.sample.is_empty() {
                for s in &b.sample {
                    println!("      └ {}", s);
                }
            }
        }
        println!();
        if !p.undefined_in_legacy_builtins.is_empty() {
            println!("    Undefined names that ARE legacy builtins (RC1):");
            for (name, n) in &p.undefined_in_legacy_builtins {
                println!("      {n:>5}  {name}");
            }
        }
        if !p.undefined_unknown.is_empty() {
            println!("    Undefined names NOT in legacy builtins (RC3):");
            for (name, n) in &p.undefined_unknown {
                println!("      {n:>5}  {name}");
            }
        }
    }
    println!();
}

/// Write the report JSON into `certs/parity/` (latest + dated snapshot) for
/// CI trend tracking.
pub fn write_parity_snapshots(report: &ParityReport, project_root: &Path) {
    let dir = project_root.join("certs/parity");
    std::fs::create_dir_all(&dir).ok();
    let json = serde_json::to_string_pretty(report).unwrap_or_default();
    std::fs::write(dir.join("latest.json"), &json).ok();
    std::fs::write(dir.join(format!("{}.json", report.date)), &json).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RC4 minimal reproducer: arena type-checks user-function call arguments,
    /// legacy does not. The 9 raw mismatch errors all share this root cause.
    #[test]
    fn rc4_call_arg_type_check_divergence() {
        let src = "دالة أضف_خطأ(رمز: نص) { }\n\
                   دالة م() {\n\
                       أضف_خطأ(901)\n\
                   }\n";
        let legacy = run_old_pipeline(src);
        let arena = run_arena_pipeline(src);
        eprintln!("LEGACY semantic errors: {}", legacy.semantic_errors.len());
        for e in &legacy.semantic_errors {
            eprintln!("  LEGACY: {}", e);
        }
        eprintln!("ARENA semantic errors: {}", arena.semantic_errors.len());
        for e in &arena.semantic_errors {
            eprintln!("  ARENA: {}", e);
        }
        assert!(
            legacy.semantic_errors.len() >= 1,
            "legacy must flag the mismatch"
        );
        assert!(
            arena.semantic_errors.len() >= 1,
            "arena must flag the mismatch"
        );
    }

    /// RC4 scenario probe: try progressively-faithful call shapes to find what
    /// suppresses legacy's call-arg type check in the full self-host program.
    #[test]
    fn rc4_scenarios() {
        let scenarios: &[(&str, &str)] = &[
            (
                "simple",
                "دالة أضف_خطأ(رمز: نص) { }\n\
                        دالة م() { أضف_خطأ(901) }\n",
            ),
            (
                "struct_param",
                "هيكل مجمع_تشخيصات { العدد: عدد }\n\
                        دالة أضف_خطأ(م: &مجمع_تشخيصات, رمز: نص) { }\n\
                        دالة م() { متغير ج = مجمع_تشخيصات { العدد: 0 }\n أضف_خطأ(&ج, 901) }\n",
            ),
            (
                "four_params",
                "هيكل نطاق { البداية: عدد }\n\
                        دالة أضف_خطأ(م: &مجمع_تشخيصات, رمز: نص, رسالة: نص, نط: نطاق) { }\n\
                        دالة م() { أضف_خطأ(&ج, 901, \"x\", نطاق) }\n",
            ),
            (
                "field_ref",
                "هيكل مجمع_تشخيصات { العدد: عدد }\n\
                        هيكل محلل { المشخصات: مجمع_تشخيصات }\n\
                        دالة أضف_خطأ(م: &مجمع_تشخيصات, رمز: نص, رسالة: نص) { }\n\
                        دالة دقق_تعبير(م: &محلل) {\n\
                            أضف_خطأ(&م.المشخصات, 901, \"المعامل الثنائي مفقود\")\n\
                        }\n",
            ),
            (
                "if_block",
                "هيكل مجمع_تشخيصات { العدد: عدد }\n\
                        هيكل محلل { المشخصات: مجمع_تشخيصات }\n\
                        هيكل عقدة { النوع: عدد, النص: نص }\n\
                        دالة أضف_خطأ(م: &مجمع_تشخيصات, رمز: نص, رسالة: نص) { }\n\
                        دالة دقق_تعبير(م: &محلل, ع: عقدة) {\n\
                            إذا ع.النوع == 6 {\n\
                                أضف_خطأ(&م.المشخصات, 901, \"المعامل الثنائي مفقود\")\n\
                            }\n\
                        }\n",
            ),
            (
                "if_else_block",
                "هيكل مجمع_تشخيصات { العدد: عدد }\n\
                        هيكل محلل { المشخصات: مجمع_تشخيصات }\n\
                        دالة خطأ_توقع_مفردة(م: &مجمع_تشخيصات, توقع: نص, وجدت: عدد) { }\n\
                        دالة سبق_تجميع(م: &محلل) {\n\
                            إذا 1 == 1 { } غير { خطأ_توقع_مفردة(&م.المشخصات, 5, 6) }\n\
                        }\n",
            ),
        ];
        for (name, src) in scenarios {
            let legacy = run_old_pipeline(src);
            let arena = run_arena_pipeline(src);
            eprintln!(
                "SCN {} legacy={} arena={}",
                name,
                legacy.semantic_errors.len(),
                arena.semantic_errors.len()
            );
            for e in legacy.semantic_errors.iter().take(2) {
                eprintln!("  LEGACY: {}", e);
            }
            for e in arena.semantic_errors.iter().take(2) {
                eprintln!("  ARENA: {}", e);
            }
        }
    }

    /// RC4 bisect harness: run both pipelines on a line range of the self-host
    /// source. Range comes from the env vars RC4_START / RC4_END (1-based).
    #[test]
    fn rc4_bisect() {
        let raw = std::fs::read_to_string("compiler/combined_self_host.sha").unwrap();
        let lines: Vec<&str> = raw.lines().collect();
        let start: usize = std::env::var("RC4_START")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1);
        let end: usize = std::env::var("RC4_END")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(lines.len());
        let slice = lines[(start - 1)..end].join("\n");
        let legacy = run_old_pipeline(&slice);
        let arena = run_arena_pipeline(&slice);
        let legacy_errs = legacy.semantic_errors.len();
        let arena_errs = arena.semantic_errors.len();
        eprintln!(
            "RC4_BISECT range={}..{} legacy={} arena={}",
            start, end, legacy_errs, arena_errs
        );
        for e in legacy.semantic_errors.iter().take(25) {
            eprintln!("  LEGACY: {}", e);
        }
        for e in arena.semantic_errors.iter().take(12) {
            eprintln!("  ARENA: {}", e);
        }
    }
}
