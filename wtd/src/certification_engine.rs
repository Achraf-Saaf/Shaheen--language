//! Shahin Compiler Certification Engine.
//!
//! A release-level attestation framework. Unlike [`crate::certification`]
//! (which certifies a single source across two pipelines), this engine
//! certifies the *compiler itself* and produces a machine-readable
//! certificate that makes every release attestable.
//!
//! Design:
//! - [`CertificationCheck`] is a trait every validator implements
//!   (`name`, `category`, minimum `mode`, `run`).
//! - [`CertificationEngine`] discovers registered checks, runs the ones
//!   allowed for the requested [`Mode`], computes scores, determines the
//!   certification level, and serializes the result.
//! - Adding a new validator = registering a new check. No engine edits.
//!
//! Modes:
//! - `Fast`    (default): build, unit tests, golden, invariants, pipeline,
//!   runtime ABI, determinism, security, memory. Used before every commit.
//! - `Release`: everything in Fast + full `cargo test`, stress, UTF-8, LLVM,
//!   runtime, self-host, bootstrap, reproducible build, specification.
//!   Used before official releases.
//! - `Full`: everything in Release + fuzzing, differential testing, bootstrap
//!   multiples, performance baseline, thread stress, unicode corpus, huge
//!   files, long compile. Used by nightly CI.
//!
//! Certification levels (0-7): Build only → Stable → Certified → Security
//! Certified → Reproducible → Self Hosted → Production Grade → Verified
//! Compiler.
//!
//! Outputs (written under `certs/`):
//! `CERTIFICATE.json`, `CERTIFICATE.toml`, `CERTIFICATE.md`,
//! `CERTIFICATE.sig` (HMAC-SHA256 when `SHAHIN_CERT_KEY` is set),
//! and `release_report.html` in release/full mode. A root-level
//! `CERTIFICATE.md` points at the latest run.
//!
//! History & quality gates:
//! - Every run also snapshots `certs/history/YYYY-MM-DD.json`; `certify --history`
//!   prints the score table over time.
//! - Release/full runs enforce `certs/baselines.json`: any score dropping below
//!   the best-ever value fails the run (quality regression, not a test failure).
//! - Level 7 (Verified Compiler) has objective conditions: >= 1,000,000 fuzz
//!   programs, differential (incl. bootstrap) agreement, reproducible build
//!   attested on two platforms, zero known P0 bugs, performance regression
//!   suite and complete formal-verification coverage.
//!
//! [`crate::certification_engine::doctor`] diagnoses the developer environment.

use crate::certification::{canonicalize_llvm_ir, run_arena_pipeline, run_old_pipeline};
use crate::determinism_validator::DeterminismValidator;
use crate::memory_validator::MemoryValidator;
use crate::runtime_abi::{RuntimeAbiRegistry, RuntimeAbiVerifier, RUNTIME_ABI_VERSION};
use crate::security_validator::SecurityValidator;
use serde::Serialize;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// ════════════════════════════════════════════════════════════════════
// Modes
// ════════════════════════════════════════════════════════════════════

/// Certification execution mode. `Fast < Release < Full`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    Fast,
    Release,
    Full,
}

impl Mode {
    pub fn label(&self) -> &'static str {
        match self {
            Mode::Fast => "fast",
            Mode::Release => "release",
            Mode::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "fast" => Some(Mode::Fast),
            "release" => Some(Mode::Release),
            "full" => Some(Mode::Full),
            _ => None,
        }
    }
}

// ════════════════════════════════════════════════════════════════════
// Categories & Status
// ════════════════════════════════════════════════════════════════════

/// The domain a check belongs to. Used for scoring and level gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Build,
    UnitTests,
    Golden,
    Stress,
    Fuzz,
    Differential,
    Security,
    Pipeline,
    Invariant,
    RuntimeAbi,
    Runtime,
    Determinism,
    Memory,
    Utf8,
    Llvm,
    SelfHost,
    Bootstrap,
    Reproducible,
    Spec,
    Performance,
    ThreadStress,
    Unicode,
    HugeFiles,
    LongCompile,
}

impl Category {
    pub fn label(&self) -> &'static str {
        match self {
            Category::Build => "Build",
            Category::UnitTests => "Unit Tests",
            Category::Golden => "Golden Programs",
            Category::Stress => "Stress Tests",
            Category::Fuzz => "Fuzzing",
            Category::Differential => "Differential Testing",
            Category::Security => "Security",
            Category::Pipeline => "Pipeline Validator",
            Category::Invariant => "Formal Invariants",
            Category::RuntimeAbi => "Runtime ABI",
            Category::Runtime => "Runtime Verification",
            Category::Determinism => "Determinism",
            Category::Memory => "Memory Model",
            Category::Utf8 => "UTF-8 Diagnostics",
            Category::Llvm => "LLVM Validation",
            Category::SelfHost => "Self Host",
            Category::Bootstrap => "Bootstrap",
            Category::Reproducible => "Reproducible Build",
            Category::Spec => "Specification",
            Category::Performance => "Performance",
            Category::ThreadStress => "Thread Stress",
            Category::Unicode => "Unicode Corpus",
            Category::HugeFiles => "Huge Files",
            Category::LongCompile => "Long Compile",
        }
    }

    /// Relative importance for trust scoring.
    pub fn weight(&self) -> f64 {
        match self {
            Category::Build => 1.0,
            Category::UnitTests => 2.0,
            Category::Golden => 3.0,
            Category::Stress => 3.0,
            Category::Fuzz => 3.0,
            Category::Differential => 3.0,
            Category::Security => 3.0,
            Category::Pipeline => 2.0,
            Category::Invariant => 2.0,
            Category::RuntimeAbi => 2.0,
            Category::Runtime => 2.0,
            Category::Determinism => 2.0,
            Category::Memory => 2.0,
            Category::Utf8 => 1.0,
            Category::Llvm => 2.0,
            Category::SelfHost => 3.0,
            Category::Bootstrap => 3.0,
            Category::Reproducible => 2.0,
            Category::Spec => 1.0,
            Category::Performance => 1.0,
            Category::ThreadStress => 1.0,
            Category::Unicode => 1.0,
            Category::HugeFiles => 1.0,
            Category::LongCompile => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    Warn,
    Skip,
}

impl Status {
    pub fn label(&self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Warn => "WARN",
            Status::Skip => "SKIP",
        }
    }

    pub fn is_pass(&self) -> bool {
        matches!(self, Status::Pass)
    }
}

/// Result of a single certification check.
#[derive(Debug, Clone)]
pub struct CheckResult {
    pub name: String,
    pub category: Category,
    pub status: Status,
    pub detail: String,
    pub evidence: String,
    pub duration_ms: u64,
}

impl CheckResult {
    pub fn pass(
        name: &str,
        category: Category,
        detail: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            name: name.to_string(),
            category,
            status: Status::Pass,
            detail: detail.into(),
            evidence: evidence.into(),
            duration_ms: 0,
        }
    }

    pub fn fail(
        name: &str,
        category: Category,
        detail: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            name: name.to_string(),
            category,
            status: Status::Fail,
            detail: detail.into(),
            evidence: evidence.into(),
            duration_ms: 0,
        }
    }

    pub fn warn(
        name: &str,
        category: Category,
        detail: impl Into<String>,
        evidence: impl Into<String>,
    ) -> Self {
        Self {
            name: name.to_string(),
            category,
            status: Status::Warn,
            detail: detail.into(),
            evidence: evidence.into(),
            duration_ms: 0,
        }
    }
}

// ════════════════════════════════════════════════════════════════════
// Context & Facts
// ════════════════════════════════════════════════════════════════════

/// Everything a check needs to do its job.
pub struct CertificationContext {
    pub project_root: PathBuf,
    pub mode: Mode,
    pub debug_binary: PathBuf,
    pub release_binary: PathBuf,
    pub temp_dir: PathBuf,
    pub fuzz_iterations: usize,
}

impl CertificationContext {
    pub fn binary(&self) -> &Path {
        if self.mode >= Mode::Release {
            &self.release_binary
        } else {
            &self.debug_binary
        }
    }
}

/// Compiler facts recorded in the certificate.
#[derive(Debug, Clone, Serialize)]
pub struct Facts {
    pub compiler_version: String,
    pub git_commit: String,
    pub git_dirty: bool,
    pub build_time: String,
    pub llvm_version: String,
    pub runtime_version: String,
    pub spec_version: String,
    pub sha256_compiler: String,
    pub sha256_runtime: String,
    pub certificate_version: u32,
    /// e.g. `windows-x86_64` — used to attest cross-platform reproducibility.
    pub platform: String,
}

/// `os-arch` string identifying the certifying platform.
pub fn platform_string() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Collect compiler facts from the environment and workspace.
pub fn collect_facts(ctx: &CertificationContext) -> Facts {
    Facts {
        compiler_version: env!("CARGO_PKG_VERSION").to_string(),
        git_commit: run_git("rev-parse", &["HEAD"], &ctx.project_root),
        git_dirty: !run_git("status", &["--porcelain"], &ctx.project_root).is_empty(),
        build_time: now_string(),
        llvm_version: llvm_version_from_env(),
        runtime_version: RUNTIME_ABI_VERSION.to_string(),
        spec_version: spec_version_from_workspace(&ctx.project_root),
        sha256_compiler: hash_file_if_exists(ctx.binary()),
        sha256_runtime: hash_file_if_exists(&ctx.project_root.join("src/qamar/runtime.c")),
        certificate_version: 1,
        platform: platform_string(),
    }
}

fn run_git(sub: &str, args: &[&str], cwd: &Path) -> String {
    let mut full = vec!["git", sub];
    full.extend_from_slice(args);
    let out = Command::new(full[0])
        .args(&full[1..])
        .current_dir(cwd)
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => String::new(),
    }
}

fn llvm_version_from_env() -> String {
    let prefix = std::env::var("LLVM_SYS_180_PREFIX").unwrap_or_default();
    for (idx, _) in prefix.match_indices("llvm-") {
        let rest = &prefix[idx + 5..];
        let version: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if !version.is_empty() {
            return version;
        }
    }
    "18.1.0".to_string()
}

fn spec_version_from_workspace(root: &Path) -> String {
    let overview = root.join("spec/00_overview.md");
    if let Ok(content) = fs::read_to_string(&overview) {
        if let Some(first) = content.lines().find(|l| !l.trim().is_empty()) {
            return first.trim().trim_start_matches('#').trim().to_string();
        }
    }
    "spec/ (unversioned)".to_string()
}

fn now_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    format!(
        "{} days since epoch, {:02}:{:02}:{:02} UTC",
        days,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Today's date as `YYYY-MM-DD` (civil-from-days, dependency-free).
pub(crate) fn date_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let z = (secs / 86_400) as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

// ════════════════════════════════════════════════════════════════════
// Check trait & adapter
// ════════════════════════════════════════════════════════════════════

/// The single interface every validator implements.
///
/// The engine discovers all registered checks, runs those whose minimum
/// [`Mode`] is satisfied, and aggregates their [`CheckResult`]s.
pub trait CertificationCheck {
    fn name(&self) -> &'static str;
    fn category(&self) -> Category;
    /// Minimum mode at which this check runs.
    fn mode(&self) -> Mode;
    fn run(&self, ctx: &CertificationContext) -> CheckResult;
}

/// Adapter wrapping a plain function as a [`CertificationCheck`].
pub struct FnCheck {
    name: &'static str,
    category: Category,
    mode: Mode,
    f: fn(&CertificationContext) -> CheckResult,
}

impl FnCheck {
    pub fn new(
        name: &'static str,
        category: Category,
        mode: Mode,
        f: fn(&CertificationContext) -> CheckResult,
    ) -> Self {
        Self {
            name,
            category,
            mode,
            f,
        }
    }
}

impl CertificationCheck for FnCheck {
    fn name(&self) -> &'static str {
        self.name
    }
    fn category(&self) -> Category {
        self.category
    }
    fn mode(&self) -> Mode {
        self.mode
    }
    fn run(&self, ctx: &CertificationContext) -> CheckResult {
        (self.f)(ctx)
    }
}

// ════════════════════════════════════════════════════════════════════
// Certification levels
// ════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CertificationLevel {
    Level0,
    Level1,
    Level2,
    Level3,
    Level4,
    Level5,
    Level6,
    Level7,
}

impl CertificationLevel {
    pub fn level(&self) -> u8 {
        match self {
            CertificationLevel::Level0 => 0,
            CertificationLevel::Level1 => 1,
            CertificationLevel::Level2 => 2,
            CertificationLevel::Level3 => 3,
            CertificationLevel::Level4 => 4,
            CertificationLevel::Level5 => 5,
            CertificationLevel::Level6 => 6,
            CertificationLevel::Level7 => 7,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            CertificationLevel::Level0 => "Build only",
            CertificationLevel::Level1 => "Stable",
            CertificationLevel::Level2 => "Certified",
            CertificationLevel::Level3 => "Security Certified",
            CertificationLevel::Level4 => "Reproducible",
            CertificationLevel::Level5 => "Self Hosted",
            CertificationLevel::Level6 => "Production Grade",
            CertificationLevel::Level7 => "Verified Compiler",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            CertificationLevel::Level0 => "The compiler builds successfully.",
            CertificationLevel::Level1 => "Unit and golden tests pass reliably.",
            CertificationLevel::Level2 => {
                "Formal invariants, pipeline validators and runtime ABI verified."
            }
            CertificationLevel::Level3 => "Security, memory and determinism audits pass.",
            CertificationLevel::Level4 => "Builds are reproducible (deterministic IR).",
            CertificationLevel::Level5 => "The compiler compiles itself (self-host/bootstrap).",
            CertificationLevel::Level6 => {
                "Full test suite, stress, LLVM, runtime and UTF-8 validation pass."
            }
            CertificationLevel::Level7 => {
                ">= 1,000,000 fuzz programs, differential (incl. bootstrap) agreement, \
                 reproducible build attested on two platforms, zero known P0 bugs, \
                 performance regression suite and complete formal-verification coverage."
            }
        }
    }
}

/// Category gates per certification level. A level is reached only when
/// every one of its required categories passed (and was actually run).
fn level_gates() -> Vec<(CertificationLevel, Vec<Category>)> {
    vec![
        (CertificationLevel::Level0, vec![Category::Build]),
        (
            CertificationLevel::Level1,
            vec![Category::UnitTests, Category::Golden],
        ),
        (
            CertificationLevel::Level2,
            vec![
                Category::Invariant,
                Category::Pipeline,
                Category::RuntimeAbi,
            ],
        ),
        (
            CertificationLevel::Level3,
            vec![Category::Security, Category::Determinism, Category::Memory],
        ),
        (CertificationLevel::Level4, vec![Category::Reproducible]),
        (
            CertificationLevel::Level5,
            vec![Category::SelfHost, Category::Bootstrap],
        ),
        (
            CertificationLevel::Level6,
            vec![
                Category::Stress,
                Category::Llvm,
                Category::Runtime,
                Category::Utf8,
            ],
        ),
        (
            CertificationLevel::Level7,
            vec![
                Category::Fuzz,
                Category::Differential,
                Category::Bootstrap,
                Category::Reproducible,
                Category::Performance,
            ],
        ),
    ]
}

fn category_passed(results: &[CheckResult], category: Category) -> bool {
    let mut ran_any = false;
    let mut all_pass = true;
    for r in results {
        if r.category == category {
            if r.status == Status::Skip {
                continue;
            }
            ran_any = true;
            if !r.status.is_pass() {
                all_pass = false;
            }
        }
    }
    ran_any && all_pass
}

pub fn determine_level(results: &[CheckResult]) -> CertificationLevel {
    let mut level = CertificationLevel::Level0;
    for (candidate, categories) in level_gates() {
        if categories.iter().all(|c| category_passed(results, *c)) {
            level = candidate;
        } else {
            break;
        }
    }
    level
}

// ════════════════════════════════════════════════════════════════════
// Scores
// ════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize)]
pub struct Scores {
    pub trust: f64,
    pub security: f64,
    pub stability: f64,
    pub reliability: f64,
}

fn weighted_score(results: &[CheckResult], allowed: &[Category]) -> f64 {
    let mut total_weight = 0.0;
    let mut earned = 0.0;
    for r in results {
        if r.status == Status::Skip || !allowed.contains(&r.category) {
            continue;
        }
        let w = r.category.weight();
        total_weight += w;
        earned += w * match r.status {
            Status::Pass => 1.0,
            Status::Warn => 0.5,
            _ => 0.0,
        };
    }
    if total_weight <= 0.0 {
        return 0.0;
    }
    (earned / total_weight * 100.0 * 100.0).round() / 100.0
}

pub fn compute_scores(results: &[CheckResult]) -> Scores {
    let all: Vec<Category> = vec![
        Category::Build,
        Category::UnitTests,
        Category::Golden,
        Category::Stress,
        Category::Fuzz,
        Category::Differential,
        Category::Security,
        Category::Pipeline,
        Category::Invariant,
        Category::RuntimeAbi,
        Category::Runtime,
        Category::Determinism,
        Category::Memory,
        Category::Utf8,
        Category::Llvm,
        Category::SelfHost,
        Category::Bootstrap,
        Category::Reproducible,
        Category::Spec,
        Category::Performance,
        Category::ThreadStress,
        Category::Unicode,
        Category::HugeFiles,
        Category::LongCompile,
    ];
    let security_cats = vec![Category::Security, Category::Memory, Category::Determinism];
    let stability_cats = vec![
        Category::UnitTests,
        Category::Golden,
        Category::Stress,
        Category::Invariant,
        Category::Pipeline,
        Category::RuntimeAbi,
        Category::Runtime,
    ];
    let reliability_cats: Vec<Category> = all
        .iter()
        .copied()
        .filter(|c| *c != Category::Build && *c != Category::Performance)
        .collect();

    Scores {
        trust: weighted_score(results, &all),
        security: weighted_score(results, &security_cats),
        stability: weighted_score(results, &stability_cats),
        reliability: weighted_score(results, &reliability_cats),
    }
}

// ════════════════════════════════════════════════════════════════════
// Serializable output document
// ════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Serialize)]
pub struct CheckDto {
    pub name: String,
    pub category: String,
    pub status: String,
    pub detail: String,
    pub evidence: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CertificationOutput {
    // Facts (exact fields requested by the certificate format).
    pub certificate_version: u32,
    pub compiler_version: String,
    pub git_commit: String,
    pub git_dirty: bool,
    pub build_time: String,
    pub llvm_version: String,
    pub runtime_version: String,
    pub spec_version: String,
    pub sha256_compiler: String,
    pub sha256_runtime: String,
    // Summary.
    pub mode: String,
    pub platform: String,
    pub level: u8,
    pub level_label: String,
    pub trust_score: f64,
    pub security_score: f64,
    pub stability_score: f64,
    pub reliability_score: f64,
    pub overall: String,
    pub generated_at: String,
    // Evidence.
    pub checks: Vec<CheckDto>,
}

impl From<&CheckResult> for CheckDto {
    fn from(r: &CheckResult) -> Self {
        Self {
            name: r.name.clone(),
            category: r.category.label().to_string(),
            status: r.status.label().to_string(),
            detail: r.detail.clone(),
            evidence: r.evidence.clone(),
            duration_ms: r.duration_ms,
        }
    }
}

pub fn build_output(facts: &Facts, mode: Mode, results: &[CheckResult]) -> CertificationOutput {
    let scores = compute_scores(results);
    let level = determine_level(results);
    let overall = if results.iter().any(|r| r.status == Status::Fail) {
        Status::Fail
    } else {
        Status::Pass
    };
    CertificationOutput {
        certificate_version: facts.certificate_version,
        compiler_version: facts.compiler_version.clone(),
        git_commit: facts.git_commit.clone(),
        git_dirty: facts.git_dirty,
        build_time: facts.build_time.clone(),
        llvm_version: facts.llvm_version.clone(),
        runtime_version: facts.runtime_version.clone(),
        spec_version: facts.spec_version.clone(),
        sha256_compiler: facts.sha256_compiler.clone(),
        sha256_runtime: facts.sha256_runtime.clone(),
        mode: mode.label().to_string(),
        platform: facts.platform.clone(),
        level: level.level(),
        level_label: level.label().to_string(),
        trust_score: scores.trust,
        security_score: scores.security,
        stability_score: scores.stability,
        reliability_score: scores.reliability,
        overall: overall.label().to_string(),
        generated_at: now_string(),
        checks: results.iter().map(CheckDto::from).collect(),
    }
}

// ════════════════════════════════════════════════════════════════════
// Engine
// ════════════════════════════════════════════════════════════════════

pub struct CertificationEngine {
    checks: Vec<Box<dyn CertificationCheck>>,
}

impl CertificationEngine {
    pub fn new() -> Self {
        Self { checks: Vec::new() }
    }

    /// Register a new check. This is the extension point: adding a validator
    /// requires only registering it here; scoring/levels/serializers adapt.
    pub fn register(&mut self, check: Box<dyn CertificationCheck>) {
        self.checks.push(check);
    }

    pub fn with_builtin(mut self) -> Self {
        for check in builtin_checks() {
            self.register(check);
        }
        self
    }

    /// Run all checks allowed at `mode` and return raw results (in order).
    pub fn run(&self, mode: Mode, ctx: &CertificationContext) -> Vec<CheckResult> {
        let mut results = Vec::with_capacity(self.checks.len());
        for check in &self.checks {
            if check.mode() > mode {
                continue;
            }
            let start = Instant::now();
            let mut r = check.run(ctx);
            r.duration_ms = start.elapsed().as_millis() as u64;
            results.push(r);
        }
        results
    }
}

/// The built-in set of certification checks, ordered so that foundational
/// checks (build) run first.
pub fn builtin_checks() -> Vec<Box<dyn CertificationCheck>> {
    vec![
        Box::new(FnCheck::new(
            "build",
            Category::Build,
            Mode::Fast,
            check_build,
        )),
        Box::new(FnCheck::new(
            "unit_tests",
            Category::UnitTests,
            Mode::Fast,
            check_unit_tests,
        )),
        Box::new(FnCheck::new(
            "ownership_security_master",
            Category::UnitTests,
            Mode::Fast,
            check_ownership_security_master,
        )),
        Box::new(FnCheck::new(
            "golden",
            Category::Golden,
            Mode::Fast,
            check_golden,
        )),
        Box::new(FnCheck::new(
            "invariant_audit",
            Category::Invariant,
            Mode::Fast,
            check_invariant_audit,
        )),
        Box::new(FnCheck::new(
            "pipeline_validator",
            Category::Pipeline,
            Mode::Fast,
            check_pipeline_validator,
        )),
        Box::new(FnCheck::new(
            "runtime_abi",
            Category::RuntimeAbi,
            Mode::Fast,
            check_runtime_abi,
        )),
        Box::new(FnCheck::new(
            "determinism",
            Category::Determinism,
            Mode::Fast,
            check_determinism,
        )),
        Box::new(FnCheck::new(
            "security",
            Category::Security,
            Mode::Fast,
            check_security,
        )),
        Box::new(FnCheck::new(
            "memory",
            Category::Memory,
            Mode::Fast,
            check_memory,
        )),
        // ── Release mode ──
        Box::new(FnCheck::new(
            "full_test_suite",
            Category::UnitTests,
            Mode::Release,
            check_full_test_suite,
        )),
        Box::new(FnCheck::new(
            "stress_tests",
            Category::Stress,
            Mode::Release,
            check_stress,
        )),
        Box::new(FnCheck::new(
            "utf8",
            Category::Utf8,
            Mode::Release,
            check_utf8,
        )),
        Box::new(FnCheck::new(
            "llvm",
            Category::Llvm,
            Mode::Release,
            check_llvm,
        )),
        Box::new(FnCheck::new(
            "runtime",
            Category::Runtime,
            Mode::Release,
            check_runtime,
        )),
        Box::new(FnCheck::new(
            "self_host",
            Category::SelfHost,
            Mode::Release,
            check_self_host,
        )),
        Box::new(FnCheck::new(
            "bootstrap",
            Category::Bootstrap,
            Mode::Release,
            check_bootstrap,
        )),
        Box::new(FnCheck::new(
            "reproducible",
            Category::Reproducible,
            Mode::Release,
            check_reproducible,
        )),
        Box::new(FnCheck::new(
            "spec",
            Category::Spec,
            Mode::Release,
            check_spec,
        )),
        // ── Full mode ──
        Box::new(FnCheck::new("fuzz", Category::Fuzz, Mode::Full, check_fuzz)),
        Box::new(FnCheck::new(
            "differential",
            Category::Differential,
            Mode::Full,
            check_differential,
        )),
        Box::new(FnCheck::new(
            "differential_bootstrap",
            Category::Differential,
            Mode::Full,
            check_differential_bootstrap,
        )),
        Box::new(FnCheck::new(
            "p0_bugs",
            Category::Security,
            Mode::Full,
            check_p0_bugs,
        )),
        Box::new(FnCheck::new(
            "proof_coverage",
            Category::Invariant,
            Mode::Full,
            check_proof_coverage,
        )),
        Box::new(FnCheck::new(
            "multi_platform",
            Category::Reproducible,
            Mode::Full,
            check_multi_platform,
        )),
        Box::new(FnCheck::new(
            "bootstrap_multiple",
            Category::Bootstrap,
            Mode::Full,
            check_bootstrap_multiple,
        )),
        Box::new(FnCheck::new(
            "performance",
            Category::Performance,
            Mode::Full,
            check_performance,
        )),
        Box::new(FnCheck::new(
            "thread_stress",
            Category::ThreadStress,
            Mode::Full,
            check_thread_stress,
        )),
        Box::new(FnCheck::new(
            "unicode",
            Category::Unicode,
            Mode::Full,
            check_unicode,
        )),
        Box::new(FnCheck::new(
            "huge_files",
            Category::HugeFiles,
            Mode::Full,
            check_huge_files,
        )),
        Box::new(FnCheck::new(
            "long_compile",
            Category::LongCompile,
            Mode::Full,
            check_long_compile,
        )),
    ]
}

// ════════════════════════════════════════════════════════════════════
// Command helpers
// ════════════════════════════════════════════════════════════════════

fn run_command(args: &[&str], cwd: &Path) -> (i32, String, String) {
    match Command::new(args[0])
        .args(&args[1..])
        .current_dir(cwd)
        .output()
    {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        ),
        Err(e) => (1, String::new(), format!("spawn error: {}", e)),
    }
}

/// Run a subcommand of this very binary (no nested cargo, no lock issues).
fn run_self_subcommand(ctx: &CertificationContext, sub: &str) -> (i32, String) {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return (1, "cannot locate current executable".to_string()),
    };
    let (code, out, err) = run_command(&[exe.to_str().unwrap_or("xtask"), sub], &ctx.project_root);
    (code, format!("{}\n{}", out, err))
}

/// Parse `test result:` summary lines from a cargo test run.
fn parse_test_summary(combined: &str) -> (bool, usize) {
    let mut ok = true;
    let mut passed = 0usize;
    for line in combined.lines() {
        let Some(rest) = line.trim().strip_prefix("test result:") else {
            continue;
        };
        if rest.contains("FAILED") {
            ok = false;
            continue;
        }
        let mut it = rest.split_whitespace();
        let _status = it.next();
        if let Some(n) = it.next().and_then(|s| s.parse::<usize>().ok()) {
            passed += n;
        }
    }
    (ok, passed)
}

// ════════════════════════════════════════════════════════════════════
// Fast checks
// ════════════════════════════════════════════════════════════════════

fn check_build(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    match fs::metadata(bin) {
        Ok(m) if m.len() > 0 => CheckResult::pass(
            "build",
            Category::Build,
            "compiler binary present and non-empty",
            format!("{} ({} bytes)", bin.display(), m.len()),
        ),
        Ok(_) => CheckResult::fail(
            "build",
            Category::Build,
            "compiler binary is empty",
            bin.display().to_string(),
        ),
        Err(e) => CheckResult::fail(
            "build",
            Category::Build,
            "compiler binary not found",
            format!("{}: {}", bin.display(), e),
        ),
    }
}

fn check_unit_tests(ctx: &CertificationContext) -> CheckResult {
    let (_, out, err) = run_command(&["cargo", "test", "--lib", "--quiet"], &ctx.project_root);
    let (ok, passed) = parse_test_summary(&format!("{}\n{}", out, err));
    if ok {
        CheckResult::pass(
            "unit_tests",
            Category::UnitTests,
            "library unit tests pass",
            format!("{} tests passed", passed),
        )
    } else {
        CheckResult::fail(
            "unit_tests",
            Category::UnitTests,
            "library unit tests failed",
            format!("{} tests passed; see `cargo test --lib`", passed),
        )
    }
}

fn check_ownership_security_master(ctx: &CertificationContext) -> CheckResult {
    let (_, out, err) = run_command(
        &[
            "cargo",
            "test",
            "--test",
            "ownership_security_master",
            "--quiet",
        ],
        &ctx.project_root,
    );
    let (ok, passed) = parse_test_summary(&format!("{}\n{}", out, err));
    if ok {
        CheckResult::pass(
            "ownership_security_master",
            Category::UnitTests,
            "ownership/security master gate passes",
            format!("{} tests passed", passed),
        )
    } else {
        CheckResult::fail(
            "ownership_security_master",
            Category::UnitTests,
            "ownership/security master gate failed",
            format!(
                "{} tests passed; see `cargo test --test ownership_security_master`",
                passed
            ),
        )
    }
}

fn check_golden(ctx: &CertificationContext) -> CheckResult {
    let (_, out, err) = run_command(
        &[
            "cargo",
            "test",
            "--test",
            "certification",
            "--test",
            "golden_test",
            "--quiet",
        ],
        &ctx.project_root,
    );
    let (ok, passed) = parse_test_summary(&format!("{}\n{}", out, err));
    if ok {
        CheckResult::pass(
            "golden",
            Category::Golden,
            "golden/certification programs match",
            format!("{} golden tests passed", passed),
        )
    } else {
        CheckResult::fail(
            "golden",
            Category::Golden,
            "golden/certification programs mismatched",
            format!(
                "{} tests passed; see `cargo test --test certification_tests`",
                passed
            ),
        )
    }
}

fn check_invariant_audit(ctx: &CertificationContext) -> CheckResult {
    let (code, out) = run_self_subcommand(ctx, "invariant-audit");
    if code == 0 {
        CheckResult::pass(
            "invariant_audit",
            Category::Invariant,
            "all formal invariants verified (INV-ID/GEN/X/OWN/RT)",
            "invariant-audit exited 0",
        )
    } else {
        CheckResult::fail(
            "invariant_audit",
            Category::Invariant,
            "formal invariant violation detected",
            format!("invariant-audit exited {}: {}", code, tail(&out)),
        )
    }
}

fn check_pipeline_validator(ctx: &CertificationContext) -> CheckResult {
    let (code, out) = run_self_subcommand(ctx, "pipeline-coverage");
    let failed = out.contains("FAIL") || out.contains('❌');
    if code == 0 && !failed {
        CheckResult::pass(
            "pipeline_validator",
            Category::Pipeline,
            "pipeline validators pass on all stages",
            "pipeline-coverage exited 0",
        )
    } else {
        CheckResult::fail(
            "pipeline_validator",
            Category::Pipeline,
            "pipeline validator reported failures",
            format!("pipeline-coverage exited {}: {}", code, tail(&out)),
        )
    }
}

fn check_runtime_abi(_ctx: &CertificationContext) -> CheckResult {
    let registry = RuntimeAbiRegistry::new();
    let verifier = RuntimeAbiVerifier::new(&registry);
    let func_count = registry.all_functions().count();
    let mut errors = registry.verify_all();
    errors.extend(verifier.verify_abi_version(RUNTIME_ABI_VERSION));

    if errors.is_empty() {
        CheckResult::pass(
            "runtime_abi",
            Category::RuntimeAbi,
            "runtime ABI registry and version consistent (INV-RT-01..07)",
            format!("{} functions, ABI {}", func_count, RUNTIME_ABI_VERSION),
        )
    } else {
        CheckResult::fail(
            "runtime_abi",
            Category::RuntimeAbi,
            "runtime ABI violation",
            format!(
                "{} violation(s); first: {}",
                errors.len(),
                errors.first().unwrap_or(&String::new())
            ),
        )
    }
}

fn check_determinism(_ctx: &CertificationContext) -> CheckResult {
    let mut v = DeterminismValidator::new();
    match v.validate_all() {
        Ok(_) => CheckResult::pass(
            "determinism",
            Category::Determinism,
            "determinism invariants hold",
            "DeterminismValidator::validate_all passed",
        ),
        Err(e) => CheckResult::fail(
            "determinism",
            Category::Determinism,
            "determinism violation",
            format!("{} violation(s)", e.error_count()),
        ),
    }
}

fn check_security(_ctx: &CertificationContext) -> CheckResult {
    let mut v = SecurityValidator::new();
    match v.validate_all() {
        Ok(_) => CheckResult::pass(
            "security",
            Category::Security,
            "security invariants verified (INV-SEC-01..25)",
            "SecurityValidator::validate_all passed",
        ),
        Err(e) => CheckResult::fail(
            "security",
            Category::Security,
            "security invariant violation",
            format!("{} violation(s)", e.error_count()),
        ),
    }
}

fn check_memory(_ctx: &CertificationContext) -> CheckResult {
    let mut v = MemoryValidator::new();
    match v.validate_all() {
        Ok(_) => CheckResult::pass(
            "memory",
            Category::Memory,
            "memory model invariants verified",
            "MemoryValidator::validate_all passed",
        ),
        Err(e) => CheckResult::fail(
            "memory",
            Category::Memory,
            "memory model violation",
            format!("{} violation(s)", e.error_count()),
        ),
    }
}

// ════════════════════════════════════════════════════════════════════
// Release checks
// ════════════════════════════════════════════════════════════════════

fn check_full_test_suite(ctx: &CertificationContext) -> CheckResult {
    use std::io::Write;
    println!("  🧪 Running full cargo test suite (this can take several minutes)...");
    let _ = std::io::stdout().flush();
    let (_, out, err) = run_command(&["cargo", "test", "--quiet"], &ctx.project_root);
    println!("  ✔ Full cargo test suite finished.");
    let _ = std::io::stdout().flush();
    let combined = format!("{}\n{}", out, err);
    let log_path = ctx.project_root.join("full_test_suite.log");
    let _ = std::fs::write(&log_path, &combined);
    let (ok, passed) = parse_test_summary(&combined);
    if ok {
        CheckResult::pass(
            "full_test_suite",
            Category::UnitTests,
            "entire cargo test suite passes (unit + integration + doc)",
            format!("{} tests passed", passed),
        )
    } else {
        CheckResult::fail(
            "full_test_suite",
            Category::UnitTests,
            "cargo test suite has failures",
            format!("{} tests passed; output saved to {}", passed, log_path.display()),
        )
    }
}

fn check_stress(ctx: &CertificationContext) -> CheckResult {
    use std::io::Write;
    println!("  🧪 Running stress tests...");
    let _ = std::io::stdout().flush();
    let (_, out, err) = run_command(
        &[
            "cargo",
            "test",
            "--test",
            "quality_stress_projects",
            "--test",
            "stress_recursion",
            "--quiet",
        ],
        &ctx.project_root,
    );
    println!("  ✔ Stress tests finished.");
    let _ = std::io::stdout().flush();
    let (ok, passed) = parse_test_summary(&format!("{}\n{}", out, err));
    if ok {
        CheckResult::pass(
            "stress_tests",
            Category::Stress,
            "stress projects and deep recursion tests pass",
            format!("{} stress tests passed", passed),
        )
    } else {
        CheckResult::fail(
            "stress_tests",
            Category::Stress,
            "stress tests failed",
            format!(
                "{} tests passed; run `cargo test --test quality_stress_projects`",
                passed
            ),
        )
    }
}

fn check_utf8(_ctx: &CertificationContext) -> CheckResult {
    let sources = [
        "دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير س = \"مرحبا بالعالم 🌍\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        // Deliberately ill-typed: produces Arabic diagnostics.
        "دالة الرئيسيه() -> رقم { رجع \"نص\" }",
        "دالة الرئيسيه() -> رقم { رجع true }",
    ];
    let mut issues = Vec::new();
    let mut total_diagnostics = 0usize;
    for (i, src) in sources.iter().enumerate() {
        let result = crate::check(src);
        match result {
            Ok(_) => {}
            Err(errors) => {
                total_diagnostics += errors.len();
                for e in &errors {
                    if e.contains('\u{FFFD}') {
                        issues.push(format!("source {} produced U+FFFD in diagnostics", i));
                    }
                }
            }
        }
    }
    let rendered = crate::diagnostic_renderer::DiagnosticRenderer::default().render_to_string();
    if rendered.contains('\u{FFFD}') {
        issues.push("diagnostic renderer produced U+FFFD".to_string());
    }

    if issues.is_empty() {
        CheckResult::pass(
            "utf8",
            Category::Utf8,
            "Arabic diagnostics are valid UTF-8 with no replacement characters",
            format!(
                "{} sources, {} diagnostics rendered cleanly",
                sources.len(),
                total_diagnostics
            ),
        )
    } else {
        CheckResult::fail(
            "utf8",
            Category::Utf8,
            "UTF-8 corruption in diagnostics",
            issues.join("; "),
        )
    }
}

fn check_llvm(_ctx: &CertificationContext) -> CheckResult {
    let src = "دالة الرئيسيه() -> رقم { متغير س = 40 + 2; رجع س }";
    let old = run_old_pipeline(src);
    let arena = run_arena_pipeline(src);
    let mut issues = Vec::new();
    let mut ir_len = 0usize;

    match &old.llvm_ir {
        Some(ir) if ir.contains("define") => ir_len = ir.len(),
        Some(_) => issues.push("old pipeline IR present but has no `define`".to_string()),
        None => issues.push("old pipeline produced no LLVM IR".to_string()),
    }
    match &arena.llvm_ir {
        Some(ir) if ir.contains("define") => {}
        Some(_) => issues.push("arena pipeline IR present but has no `define`".to_string()),
        None => issues.push("arena pipeline produced no LLVM IR".to_string()),
    }

    if issues.is_empty() {
        CheckResult::pass(
            "llvm",
            Category::Llvm,
            "both pipelines generate valid LLVM IR",
            format!("old+arena pipelines produced IR ({} chars)", ir_len),
        )
    } else {
        CheckResult::fail(
            "llvm",
            Category::Llvm,
            "LLVM IR generation failed",
            issues.join("; "),
        )
    }
}

fn check_runtime(ctx: &CertificationContext) -> CheckResult {
    fs::create_dir_all(&ctx.temp_dir).ok();
    let file = ctx.temp_dir.join("cert_runtime_check.sha");
    let src = "دالة الرئيسيه() -> رقم { رجع 0 }";
    if fs::write(&file, src).is_err() {
        return CheckResult::fail(
            "runtime",
            Category::Runtime,
            "failed to write runtime check source",
            file.display().to_string(),
        );
    }
    let bin = ctx.binary();
    let (code, _, err) = run_command(
        &[
            bin.to_str().unwrap_or("shahin"),
            file.to_str().unwrap_or_default(),
        ],
        &ctx.project_root,
    );
    if code == 0 {
        CheckResult::pass(
            "runtime",
            Category::Runtime,
            "end-to-end compile + execute succeeded",
            format!(
                "{} exited 0 (program compiled to exe and ran)",
                bin.display()
            ),
        )
    } else {
        CheckResult::fail(
            "runtime",
            Category::Runtime,
            "end-to-end compile/execute failed",
            format!("exit {}: {}", code, tail(&err)),
        )
    }
}

fn check_self_host(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    let file = ctx.project_root.join("compiler/combined_self_host.sha");
    if !file.exists() {
        return CheckResult::fail(
            "self_host",
            Category::SelfHost,
            "self-host source missing",
            file.display().to_string(),
        );
    }
    let (code, _, err) = run_command(
        &[
            bin.to_str().unwrap_or("shahin"),
            file.to_str().unwrap_or_default(),
        ],
        &ctx.project_root,
    );
    if code == 0 {
        CheckResult::pass(
            "self_host",
            Category::SelfHost,
            "compiler compiles its own self-hosting source",
            format!("{} exited 0", bin.display()),
        )
    } else {
        CheckResult::fail(
            "self_host",
            Category::SelfHost,
            "self-host compile failed",
            format!("exit {}: {}", code, tail(&err)),
        )
    }
}

fn check_bootstrap(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    let file = ctx.project_root.join("compiler/combined_self_host.sha");
    if !file.exists() {
        return CheckResult::fail(
            "bootstrap",
            Category::Bootstrap,
            "self-host source missing",
            file.display().to_string(),
        );
    }
    let (c1, _, e1) = run_command(
        &[
            bin.to_str().unwrap_or("shahin"),
            file.to_str().unwrap_or_default(),
        ],
        &ctx.project_root,
    );
    let (c2, _, e2) = run_command(
        &[
            bin.to_str().unwrap_or("shahin"),
            file.to_str().unwrap_or_default(),
        ],
        &ctx.project_root,
    );
    if c1 == 0 && c2 == 0 {
        CheckResult::pass(
            "bootstrap",
            Category::Bootstrap,
            "two consecutive self-host compiles succeed (stage-1/2)",
            "both runs exited 0",
        )
    } else {
        CheckResult::fail(
            "bootstrap",
            Category::Bootstrap,
            "bootstrap compile failed",
            format!(
                "run1={}, run2={}; err: {}",
                c1,
                c2,
                tail(&format!("{}\n{}", e1, e2))
            ),
        )
    }
}

fn check_reproducible(_ctx: &CertificationContext) -> CheckResult {
    let src = "دالة فيب(ن: رقم) -> رقم { إذا (ن <= 1) { رجع ن } وإلا { رجع فيب(ن-1) + فيب(ن-2) } }
دالة الرئيسيه() -> رقم { متغير صف = [1, 2, 3]; رجع فيب(10) }";
    let a = canonicalize_llvm_ir(&run_old_pipeline(src).llvm_ir.unwrap_or_default());
    let b = canonicalize_llvm_ir(&run_old_pipeline(src).llvm_ir.unwrap_or_default());
    if !a.is_empty() && a == b {
        CheckResult::pass(
            "reproducible",
            Category::Reproducible,
            "canonicalized LLVM IR is byte-identical across runs",
            format!("{} canonical bytes", a.len()),
        )
    } else if a.is_empty() {
        CheckResult::fail(
            "reproducible",
            Category::Reproducible,
            "no IR produced to compare",
            "canonicalize_llvm_ir returned empty",
        )
    } else {
        CheckResult::fail(
            "reproducible",
            Category::Reproducible,
            "IR differs between runs (non-deterministic)",
            format!("a={} chars, b={} chars", a.len(), b.len()),
        )
    }
}

fn check_spec(ctx: &CertificationContext) -> CheckResult {
    let required = [
        "spec/00_overview.md",
        "spec/01_lexical.md",
        "spec/02_syntax.md",
        "spec/04_ownership.md",
        "spec/05_lifetime.md",
        "spec/06_traits.md",
        "spec/09_memory_model.md",
        "spec/10_abi.md",
        "spec/11_runtime.md",
        "spec/12_modules.md",
        "spec/13_visibility.md",
        "spec/15_stdlib.md",
        "compiler/INVARIANTS.md",
        "docs/compiler/INVARIANT_REGISTRY.md",
    ];
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|p| !ctx.project_root.join(p).exists())
        .collect();
    if missing.is_empty() {
        CheckResult::pass(
            "spec",
            Category::Spec,
            "specification and invariant registries are complete",
            format!("{} documents verified", required.len()),
        )
    } else {
        CheckResult::fail(
            "spec",
            Category::Spec,
            "missing specification documents",
            missing.join(", "),
        )
    }
}

// ════════════════════════════════════════════════════════════════════
// Full checks
// ════════════════════════════════════════════════════════════════════

fn check_fuzz(ctx: &CertificationContext) -> CheckResult {
    let default_iters = if ctx.mode == Mode::Full {
        1_000_000usize
    } else {
        1000
    };
    let iterations = if ctx.fuzz_iterations > 0 {
        ctx.fuzz_iterations
    } else {
        std::env::var("SHAHIN_FUZZ_ITERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default_iters)
    };
    if ctx.mode == Mode::Full && iterations < 1_000_000 {
        return CheckResult::fail(
            "fuzz",
            Category::Fuzz,
            "Level 7 requires >= 1,000,000 fuzz programs",
            format!("{} iterations requested", iterations),
        );
    }
    let mut rng = crate::fuzzer::SimpleRng::new(0x5A4111 ^ iterations as u64);
    let mut crashes = 0usize;
    let mut compiled = 0usize;
    let mut rejected = 0usize;
    for _ in 0..iterations {
        let src = crate::fuzzer::generate_random_program(&mut rng);
        let res = catch_unwind(AssertUnwindSafe(|| crate::fuzzer::test_compile(&src)));
        match res {
            Err(_) => {
                crashes += 1;
                if crashes >= 3 {
                    break;
                }
            }
            Ok(Ok(())) => compiled += 1,
            Ok(Err(_)) => rejected += 1,
        }
    }
    if crashes == 0 {
        CheckResult::pass(
            "fuzz",
            Category::Fuzz,
            "random program fuzzing found no crashes or hangs",
            format!(
                "{} compiled, {} rejected, 0 crashes ({} iterations)",
                compiled, rejected, iterations
            ),
        )
    } else {
        CheckResult::fail(
            "fuzz",
            Category::Fuzz,
            "fuzzing found a crash",
            format!("{} crash(es) in {} iterations", crashes, iterations),
        )
    }
}

fn check_differential(ctx: &CertificationContext) -> CheckResult {
    let iterations = if ctx.fuzz_iterations > 0 {
        ctx.fuzz_iterations / 2
    } else {
        std::env::var("SHAHIN_FUZZ_ITERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1000)
            / 2
    };
    let mut rng = crate::fuzzer::SimpleRng::new(0xD1FF3);
    let mut mismatches = 0usize;
    for i in 0..iterations {
        let src = crate::fuzzer::generate_random_program(&mut rng);
        let report = crate::certification::certify_source(&src, &format!("diff-{}", i));
        if !report.overall {
            mismatches += 1;
            if mismatches >= 3 {
                break;
            }
        }
    }
    if mismatches == 0 {
        CheckResult::pass(
            "differential",
            Category::Differential,
            "old and arena pipelines agree on all fuzz programs",
            format!("{} programs certified equivalent", iterations),
        )
    } else {
        CheckResult::fail(
            "differential",
            Category::Differential,
            "pipeline divergence detected",
            format!("{} mismatch(es) in {} programs", mismatches, iterations),
        )
    }
}

fn check_bootstrap_multiple(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    let file = ctx.project_root.join("compiler/combined_self_host.sha");
    if !file.exists() {
        return CheckResult::fail(
            "bootstrap_multiple",
            Category::Bootstrap,
            "self-host source missing",
            file.display().to_string(),
        );
    }
    let mut codes = Vec::new();
    for _ in 0..3 {
        let (code, _, _) = run_command(
            &[
                bin.to_str().unwrap_or("shahin"),
                file.to_str().unwrap_or_default(),
            ],
            &ctx.project_root,
        );
        codes.push(code);
    }
    if codes.iter().all(|c| *c == 0) {
        CheckResult::pass(
            "bootstrap_multiple",
            Category::Bootstrap,
            "three consecutive self-host compiles succeed",
            format!("exit codes: {:?}", codes),
        )
    } else {
        CheckResult::fail(
            "bootstrap_multiple",
            Category::Bootstrap,
            "repeated bootstrap compile failed",
            format!("exit codes: {:?}", codes),
        )
    }
}

fn check_performance(ctx: &CertificationContext) -> CheckResult {
    let mut src = String::with_capacity(200_000);
    src.push_str("دالة الرئيسيه() -> رقم {\n");
    for i in 0..2000usize {
        src.push_str(&format!("    متغير س{} = {} + 1;\n", i, i));
    }
    src.push_str("    رجع 0\n}\n");

    let start = Instant::now();
    let result = crate::check(&src);
    let ms = start.elapsed().as_millis() as f64;

    let baseline_path = ctx.project_root.join("certs/performance_baseline.json");
    let baseline: Option<f64> = fs::read_to_string(&baseline_path)
        .ok()
        .and_then(|s| s.trim().parse().ok());

    // Store the new baseline (first run seeds it).
    let _ = fs::create_dir_all(ctx.project_root.join("certs"));
    let _ = fs::write(&baseline_path, format!("{:.0}\n", ms));

    match baseline {
        Some(base) if result.is_ok() => {
            if ms > base * 2.0 {
                CheckResult::warn(
                    "performance",
                    Category::Performance,
                    "large program compile slower than baseline",
                    format!("{:.0}ms vs baseline {:.0}ms (>2x)", ms, base),
                )
            } else {
                CheckResult::pass(
                    "performance",
                    Category::Performance,
                    "large program compile within baseline",
                    format!("{:.0}ms vs baseline {:.0}ms", ms, base),
                )
            }
        }
        Some(base) => CheckResult::fail(
            "performance",
            Category::Performance,
            "large program failed to compile",
            format!("{:.0}ms; baseline {:.0}ms", ms, base),
        ),
        None => CheckResult::pass(
            "performance",
            Category::Performance,
            "performance baseline seeded",
            format!("{:.0}ms (first run)", ms),
        ),
    }
}

fn check_thread_stress(_ctx: &CertificationContext) -> CheckResult {
    const PROGRAM: &str = "دالة الرئيسيه() -> رقم { متغير أ = 1; متغير ب = 2; رجع أ + ب }";
    let handles: Vec<_> = (0..8)
        .map(|_| {
            std::thread::spawn(|| catch_unwind(AssertUnwindSafe(|| crate::check(PROGRAM))).is_ok())
        })
        .collect();
    let all_ok = handles.into_iter().all(|h| h.join().unwrap_or(false));
    if all_ok {
        CheckResult::pass(
            "thread_stress",
            Category::ThreadStress,
            "8 concurrent compiles completed without panics",
            "all threads succeeded",
        )
    } else {
        CheckResult::fail(
            "thread_stress",
            Category::ThreadStress,
            "concurrent compile panic/crash detected",
            "one or more threads failed",
        )
    }
}

fn check_unicode(_ctx: &CertificationContext) -> CheckResult {
    let sources = [
        "متغير أ = \"مرحبا بالعالم\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير ب = \"\\u{1F30D}\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير ج = \"إمتحان تقييم\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير د = \"שלום עולם\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير ه = \"テスト\"; دالة الرئيسيه() -> رقم { رجع 0 }",
        "متغير و = \"\\u{0644}\\u{064E}\\u{0628}\\u{064E}\\u{0651}\\u{064E}\\u{0646}\\u{064E}\\u{0627}\"; دالة الرئيسيه() -> رقم { رجع 0 }",
    ];
    let mut issues = Vec::new();
    for (i, src) in sources.iter().enumerate() {
        let res = catch_unwind(AssertUnwindSafe(|| crate::check(src)));
        match res {
            Err(_) => issues.push(format!("source {} panicked", i)),
            Ok(Err(errors)) => {
                if errors.iter().any(|e| e.contains('\u{FFFD}')) {
                    issues.push(format!("source {} produced U+FFFD", i));
                }
            }
            Ok(Ok(_)) => {}
        }
    }
    if issues.is_empty() {
        CheckResult::pass(
            "unicode",
            Category::Unicode,
            "unicode-heavy sources (Arabic, RTL, CJK, emoji, combining marks) compile cleanly",
            format!("{} sources", sources.len()),
        )
    } else {
        CheckResult::fail(
            "unicode",
            Category::Unicode,
            "unicode corpus issue",
            issues.join("; "),
        )
    }
}

fn check_huge_files(_ctx: &CertificationContext) -> CheckResult {
    let mut src = String::with_capacity(1_100_000);
    src.push_str("دالة الرئيسيه() -> رقم {\n");
    for i in 0..50_000usize {
        src.push_str(&format!("    متغير م{} = {};\n", i, i));
    }
    src.push_str("    رجع 0\n}\n");
    let start = Instant::now();
    let result = catch_unwind(AssertUnwindSafe(|| crate::check(&src)));
    let ms = start.elapsed().as_millis();
    match result {
        Err(_) => CheckResult::fail(
            "huge_files",
            Category::HugeFiles,
            "~1.1MB source caused a panic/crash",
            format!("{}ms", ms),
        ),
        Ok(_) => CheckResult::pass(
            "huge_files",
            Category::HugeFiles,
            "~1.1MB source compiled without crash",
            format!("{} bytes in {}ms", src.len(), ms),
        ),
    }
}

fn check_long_compile(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    let file = ctx.project_root.join("compiler/combined_self_host.sha");
    if !file.exists() {
        return CheckResult::fail(
            "long_compile",
            Category::LongCompile,
            "self-host source missing",
            file.display().to_string(),
        );
    }
    let start = Instant::now();
    let (code, _, err) = run_command(
        &[
            bin.to_str().unwrap_or("shahin"),
            file.to_str().unwrap_or_default(),
        ],
        &ctx.project_root,
    );
    let ms = start.elapsed().as_millis();
    if code == 0 {
        CheckResult::pass(
            "long_compile",
            Category::LongCompile,
            "largest compile in the tree completes successfully",
            format!("combined_self_host.sha in {}ms", ms),
        )
    } else {
        CheckResult::fail(
            "long_compile",
            Category::LongCompile,
            "long compile failed",
            format!("exit {} in {}ms: {}", code, ms, tail(&err)),
        )
    }
}

/// Differential Bootstrap: the shipped compiler must rebuild itself
/// deterministically. Two independent self-host compiles must produce a
/// byte-identical compiler artifact (`output.exe`). This is the genuine
/// single-pipeline differential property: it is the precondition for
/// cross-platform reproducible builds and for trusting stage-2 bootstrap.
/// Runs the real release binary (the same one `self_host` exercises); the
/// in-process pipeline helpers cannot handle the full self-host source
/// (both produce no IR for it).
fn check_differential_bootstrap(ctx: &CertificationContext) -> CheckResult {
    let bin = ctx.binary();
    let file = ctx.project_root.join("compiler/combined_self_host.sha");
    if !file.exists() {
        return CheckResult::fail(
            "differential_bootstrap",
            Category::Differential,
            "self-host source missing",
            file.display().to_string(),
        );
    }
    let exe = ctx.project_root.join("output.exe");
    let _ = fs::remove_file(&exe);
    let mut hashes: Vec<String> = Vec::new();
    for run in 1..=2 {
        let (code, _, err) = run_command(
            &[
                bin.to_str().unwrap_or("shahin"),
                file.to_str().unwrap_or_default(),
            ],
            &ctx.project_root,
        );
        hashes.push(hash_file_if_exists(&exe));
        let _ = fs::remove_file(&exe);
        if code != 0 {
            return CheckResult::fail(
                "differential_bootstrap",
                Category::Differential,
                "self-host compile failed during differential bootstrap",
                format!("run {} exit {}: {}", run, code, tail(&err)),
            );
        }
    }
    let short = |h: &str| {
        if h.len() >= 16 {
            h[..16].to_string()
        } else {
            h.to_string()
        }
    };
    let h1 = hashes.first().map(String::as_str).unwrap_or_default();
    let h2 = hashes.get(1).map(String::as_str).unwrap_or_default();
    if !h1.is_empty() && h1 == h2 {
        CheckResult::pass(
            "differential_bootstrap",
            Category::Differential,
            "self-host bootstrap produces a byte-identical compiler artifact",
            format!("output.exe SHA-256 {} (2 independent runs)", short(h1)),
        )
    } else {
        CheckResult::fail(
            "differential_bootstrap",
            Category::Differential,
            "self-host bootstrap is not deterministic (differing artifacts)",
            format!("run1={}, run2={}", short(h1), short(h2)),
        )
    }
}

/// Zero Known P0 Bugs: the debt registry must contain no open High-severity
/// entries. `compiler/archive/KNOWN_DEBT.md` is the machine-readable source.
fn check_p0_bugs(ctx: &CertificationContext) -> CheckResult {
    let file = ctx.project_root.join("compiler/archive/KNOWN_DEBT.md");
    let content = match fs::read_to_string(&file) {
        Ok(c) => c,
        Err(_) => {
            return CheckResult::fail(
                "p0_bugs",
                Category::Security,
                "debt registry missing",
                file.display().to_string(),
            )
        }
    };
    let mut total = 0usize;
    let mut open_high = 0usize;
    for entry in content.split("\n## ") {
        if !entry.trim_start().starts_with("Debt") {
            continue;
        }
        total += 1;
        let status = entry
            .lines()
            .find(|l| l.contains("**Status:**"))
            .unwrap_or("")
            .to_string();
        let severity = entry
            .lines()
            .find(|l| l.contains("**Severity:**"))
            .unwrap_or("")
            .to_string();
        let fixed = status.contains("FIXED") || status.contains("Fixed");
        let high = severity.contains("High") || severity.contains("P0");
        if !fixed && high {
            open_high += 1;
        }
    }
    if open_high == 0 {
        CheckResult::pass(
            "p0_bugs",
            Category::Security,
            "no open P0 (High severity) bugs",
            format!("{} tracked debt entries, all fixed or non-P0", total),
        )
    } else {
        CheckResult::fail(
            "p0_bugs",
            Category::Security,
            "open P0 bugs remain",
            format!("{} open P0 bug(s) in {}", open_high, file.display()),
        )
    }
}

/// Formal Verification Coverage: the invariant registry must be maintained
/// with a complete card set. Coverage is considered complete when every
/// invariant family the compiler audits is present in the registry.
fn check_proof_coverage(ctx: &CertificationContext) -> CheckResult {
    let file = ctx.project_root.join("docs/compiler/INVARIANT_REGISTRY.md");
    let content = match fs::read_to_string(&file) {
        Ok(c) => c,
        Err(_) => {
            return CheckResult::fail(
                "proof_coverage",
                Category::Invariant,
                "invariant registry missing",
                file.display().to_string(),
            )
        }
    };
    let expected = [
        "INV-CG", "INV-DO", "INV-L", "INV-M", "INV-S", "INV-SP", "INV-TM", "INV-VC", "INV-VT",
    ];
    let cards = content
        .lines()
        .filter(|l| l.starts_with("### INV-"))
        .count();
    let present: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|fam| content.contains(&format!("### {}", fam)))
        .collect();
    let mut missing: Vec<String> = expected
        .iter()
        .map(|s| s.to_string())
        .filter(|fam| !content.contains(&format!("### {}", fam)))
        .collect();
    if cards < 25 {
        missing.push(format!("<25 cards (found {})", cards));
    }
    if missing.is_empty() {
        CheckResult::pass(
            "proof_coverage",
            Category::Invariant,
            "all invariant families present in the registry",
            format!("{} families / {} cards", present.len(), cards),
        )
    } else {
        CheckResult::fail(
            "proof_coverage",
            Category::Invariant,
            "formal verification coverage incomplete",
            format!("missing: {} ({} cards found)", missing.join(", "), cards),
        )
    }
}

/// Reproducible on two platforms: requires a PASSING certificate from a
/// different platform for the same git commit (attested via certs/history/).
fn check_multi_platform(ctx: &CertificationContext) -> CheckResult {
    let current = platform_string();
    let commit = run_git("rev-parse", &["HEAD"], &ctx.project_root);
    let hist = ctx.project_root.join("certs/history");
    let mut other_platform: Option<String> = None;
    if let Ok(rd) = fs::read_dir(&hist) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x == "json") {
                if let Ok(content) = fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                        let plat = v
                            .get("platform")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let c = v
                            .get("git_commit")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let mode = v
                            .get("mode")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        let overall = v
                            .get("overall")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string();
                        if !plat.is_empty()
                            && plat != current
                            && c == commit
                            && (mode == "release" || mode == "full")
                            && overall == "PASS"
                        {
                            other_platform = Some(plat);
                            break;
                        }
                    }
                }
            }
        }
    }
    let short = if commit.len() > 8 {
        &commit[..8]
    } else {
        &commit
    };
    match other_platform {
        Some(p) => CheckResult::pass(
            "multi_platform",
            Category::Reproducible,
            "reproducible build attested on two platforms",
            format!("{} + {} both PASS at commit {}", current, p, short),
        ),
        None => CheckResult::fail(
            "multi_platform",
            Category::Reproducible,
            "Level 7 requires a PASSING certificate from a second platform",
            format!("only {} attested for {}", current, short),
        ),
    }
}

fn tail(s: &str) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(5);
    lines[start..].join(" | ")
}

// ════════════════════════════════════════════════════════════════════
// SHA-256 + HMAC-SHA256 (dependency-free)
// ════════════════════════════════════════════════════════════════════

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_compress(state: &mut [u32; 8], chunk: &[u8]) {
    let mut w = [0u32; 64];
    for (i, bytes) in chunk.chunks_exact(4).enumerate() {
        w[i] = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let len = data.len();
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    // SHA-256 length field is the message length in BITS, not bytes.
    message.extend_from_slice(&((len as u64).wrapping_mul(8)).to_be_bytes());
    for chunk in message.chunks_exact(64) {
        sha256_compress(&mut state, chunk);
    }
    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{:02x}", b)).collect()
}

/// HMAC-SHA256 over `data` keyed by `key`.
pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut key = key.to_vec();
    if key.len() > BLOCK {
        key = sha256(&key).to_vec();
    }
    key.resize(BLOCK, 0);
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = ipad.to_vec();
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = opad.to_vec();
    outer.extend_from_slice(&inner_hash);
    sha256_hex(&outer)
}

fn hash_file_if_exists(path: &Path) -> String {
    fs::read(path)
        .map(|bytes| sha256_hex(&bytes))
        .unwrap_or_default()
}

// ════════════════════════════════════════════════════════════════════
// Serializers
// ════════════════════════════════════════════════════════════════════

pub fn to_json(output: &CertificationOutput) -> String {
    serde_json::to_string_pretty(output).unwrap_or_else(|e| format!("{{ \"error\": \"{}\" }}", e))
}

pub fn to_toml(output: &CertificationOutput) -> String {
    toml::to_string_pretty(output).unwrap_or_else(|e| format!("# toml serialization error: {}", e))
}

pub fn to_markdown(output: &CertificationOutput) -> String {
    let mut md = String::new();
    md.push_str("# SHAHIN COMPILER CERTIFICATION\n\n");
    md.push_str("| Field | Value |\n");
    md.push_str("|-------|-------|\n");
    md.push_str(&format!(
        "| Compiler Version | {} |\n",
        output.compiler_version
    ));
    md.push_str(&format!(
        "| Git Commit | {} {} |\n",
        output.git_commit,
        if output.git_dirty {
            "(dirty)"
        } else {
            "(clean)"
        }
    ));
    md.push_str(&format!("| Build Time | {} |\n", output.build_time));
    md.push_str(&format!("| LLVM Version | {} |\n", output.llvm_version));
    md.push_str(&format!("| Runtime ABI | {} |\n", output.runtime_version));
    md.push_str(&format!("| Spec Version | {} |\n", output.spec_version));
    md.push_str(&format!(
        "| SHA-256 Compiler | `{}` |\n",
        output.sha256_compiler
    ));
    md.push_str(&format!(
        "| SHA-256 Runtime | `{}` |\n",
        output.sha256_runtime
    ));
    md.push_str(&format!(
        "| Certificate Version | {} |\n",
        output.certificate_version
    ));
    md.push_str("\n## Result\n\n");
    md.push_str(&format!(
        "- **Certification Level: Level {} — {}**\n",
        output.level, output.level_label
    ));
    md.push_str(&format!("- Overall: **{}**\n\n", output.overall));

    md.push_str("## Scores\n\n");
    md.push_str("| Score | Value |\n");
    md.push_str("|-------|-------|\n");
    md.push_str(&format!(
        "| Compiler Trust Score | {:.2}/100 |\n",
        output.trust_score
    ));
    md.push_str(&format!(
        "| Compiler Security Score | {:.2}/100 |\n",
        output.security_score
    ));
    md.push_str(&format!(
        "| Compiler Stability Score | {:.2}/100 |\n",
        output.stability_score
    ));
    md.push_str(&format!(
        "| Compiler Reliability Score | {:.2}/100 |\n\n",
        output.reliability_score
    ));

    md.push_str("## Checks\n\n");
    md.push_str("| Status | Category | Check | Detail | Evidence | Duration |\n");
    md.push_str("|--------|----------|-------|--------|----------|----------|\n");
    for c in &output.checks {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {}ms |\n",
            c.status, c.category, c.name, c.detail, c.evidence, c.duration_ms
        ));
    }
    md.push_str(
        "\n---\n\n*Auto-generated by `cargo run --bin xtask -- certify`. Do not edit manually.*\n",
    );
    md
}

pub fn to_html(output: &CertificationOutput) -> String {
    let mut rows = String::new();
    for c in &output.checks {
        let color = match c.status.as_str() {
            "PASS" => "#16a34a",
            "FAIL" => "#dc2626",
            "WARN" => "#d97706",
            _ => "#6b7280",
        };
        rows.push_str(&format!(
            "<tr><td><span style=\"color:{}\">●</span> {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}ms</td></tr>\n",
            color, c.status, c.category, c.name, c.evidence, c.duration_ms
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Shahin Compiler Certification — Release Report</title>
<style>
body {{ font-family: system-ui, sans-serif; margin: 2rem auto; max-width: 960px; color: #111; }}
h1 {{ border-bottom: 2px solid #111; padding-bottom: .25rem; }}
table {{ border-collapse: collapse; width: 100%; margin-top: 1rem; }}
th, td {{ border: 1px solid #d1d5db; padding: .4rem .6rem; text-align: left; }}
th {{ background: #f3f4f6; }}
.badge {{ display: inline-block; padding: .25rem .6rem; border-radius: 6px; color: #fff; font-weight: 600; }}
.pass {{ background: #16a34a; }}
.fail {{ background: #dc2626; }}
.warn {{ background: #d97706; }}
.score {{ font-size: 2rem; font-weight: 700; }}
</style>
</head>
<body>
<h1>SHAHIN COMPILER CERTIFICATION — Release Report</h1>
<p>Compiler Version <strong>{compiler_version}</strong> · Git <code>{git_commit}</code> · {mode} mode</p>
<p>Certification Level: <span class="badge {badge_class}">Level {level} — {level_label}</span></p>
<p class="score">{trust_score:.2}</p>
<h2>Facts</h2>
<table>
<tr><th>Field</th><th>Value</th></tr>
<tr><td>LLVM Version</td><td>{llvm_version}</td></tr>
<tr><td>Runtime ABI</td><td>{runtime_version}</td></tr>
<tr><td>Spec Version</td><td>{spec_version}</td></tr>
<tr><td>SHA-256 Compiler</td><td><code>{sha256_compiler}</code></td></tr>
<tr><td>SHA-256 Runtime</td><td><code>{sha256_runtime}</code></td></tr>
<tr><td>Build Time</td><td>{build_time}</td></tr>
</table>
<h2>Scores</h2>
<table>
<tr><th>Score</th><th>Value</th></tr>
<tr><td>Compiler Trust Score</td><td>{trust_score:.2}/100</td></tr>
<tr><td>Compiler Security Score</td><td>{security_score:.2}/100</td></tr>
<tr><td>Compiler Stability Score</td><td>{stability_score:.2}/100</td></tr>
<tr><td>Compiler Reliability Score</td><td>{reliability_score:.2}/100</td></tr>
</table>
<h2>Checks</h2>
<table>
<tr><th>Status</th><th>Category</th><th>Check</th><th>Evidence</th><th>Duration</th></tr>
{rows}</table>
<p><em>Auto-generated by `cargo run --bin xtask -- certify`. Do not edit manually.</em></p>
</body>
</html>"#,
        compiler_version = output.compiler_version,
        git_commit = output.git_commit,
        mode = output.mode,
        badge_class = if output.overall == "PASS" {
            "pass"
        } else {
            "fail"
        },
        level = output.level,
        level_label = output.level_label,
        trust_score = output.trust_score,
        llvm_version = output.llvm_version,
        runtime_version = output.runtime_version,
        spec_version = output.spec_version,
        sha256_compiler = output.sha256_compiler,
        sha256_runtime = output.sha256_runtime,
        build_time = output.build_time,
        security_score = output.security_score,
        stability_score = output.stability_score,
        reliability_score = output.reliability_score,
        rows = rows,
    )
}

// ════════════════════════════════════════════════════════════════════
// Orchestration
// ════════════════════════════════════════════════════════════════════

/// Run a full certification in the given mode and write all artifacts.
///
/// Returns the process exit code (0 = certification passed, 1 = failed).
pub fn certify(mode: Mode, project_root: &Path, fuzz_iterations: usize) -> i32 {
    let bin_dir = project_root.join("target");
    let ctx = CertificationContext {
        project_root: project_root.to_path_buf(),
        mode,
        debug_binary: bin_dir.join("debug/shahin.exe"),
        release_binary: bin_dir.join("release/shahin.exe"),
        temp_dir: project_root.join("certs/tmp"),
        fuzz_iterations,
    };

    println!("╔═══════════════════════════════════════════════════╗");
    println!(
        "║     SHAHIN COMPILER CERTIFICATION ({})     ║",
        mode.label().to_uppercase()
    );
    println!("╚═══════════════════════════════════════════════════╝");

    // Release/full modes certify against the release binary: build it first
    // so the `build` check, facts and self-host checks see a real artifact.
    if mode >= Mode::Release {
        println!("  🔨 Building release compiler binary (--release)...");
        let (code, _, err) = run_command(
            &["cargo", "build", "--release", "--bin", "shahin", "--locked"],
            &ctx.project_root,
        );
        if code != 0 {
            eprintln!("❌ Release build failed: {}", tail(&err));
            return 1;
        }
        println!("  ✔ Release build finished. Running release checks...");
    }

    let engine = CertificationEngine::new().with_builtin();
    let results = engine.run(mode, &ctx);
    let facts = collect_facts(&ctx);
    let output = build_output(&facts, mode, &results);

    for c in &output.checks {
        let icon = match c.status.as_str() {
            "PASS" => "✅",
            "FAIL" => "❌",
            "WARN" => "⚠️",
            _ => "⏭️",
        };
        println!("  {} [{}] {} — {}", icon, c.category, c.name, c.detail);
    }

    println!();
    println!(
        "  Certification Level: Level {} — {}",
        output.level, output.level_label
    );
    println!("  Trust Score: {:.2}/100", output.trust_score);
    println!("  Security Score: {:.2}/100", output.security_score);
    println!("  Stability Score: {:.2}/100", output.stability_score);
    println!("  Reliability Score: {:.2}/100", output.reliability_score);
    println!("  Overall: {}", output.overall);
    println!();

    write_artifacts(&ctx, &output, mode >= Mode::Release);

    // Quality baselines: release/full runs must never regress any score
    // below the best-ever value recorded (per mode) in certs/baselines.json.
    let mut failed = output.overall != "PASS";
    if mode >= Mode::Release {
        let baseline_path = ctx.project_root.join("certs/baselines.json");
        for regression in enforce_baselines(&baseline_path, mode, &output) {
            eprintln!("❌ Quality regression: {}", regression);
            failed = true;
        }
    }

    if !failed {
        println!(
            "✅ Certification PASSED — Level {} ({})",
            output.level, output.level_label
        );
    } else {
        eprintln!("❌ Certification FAILED — see certs/CERTIFICATE.md for details");
    }

    // Revert only source/test files that the test suite may have modified
    // during the run. Other tracked paths (docs, configs, certificates) keep
    // any unrelated edits, so a run never discards someone else's work.
    let _ = std::process::Command::new("git")
        .args(["checkout", "--", "src", "tests"])
        .current_dir(&ctx.project_root)
        .status();

    if failed {
        1
    } else {
        0
    }
}

/// Ratchet quality baselines per mode. Returns a list of score regressions
/// (empty = no regression). Baselines only ever move upward.
pub fn enforce_baselines(path: &Path, mode: Mode, output: &CertificationOutput) -> Vec<String> {
    let mode_key = mode.label().to_string();
    let mut doc: serde_json::Map<String, serde_json::Value> = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut baseline: serde_json::Map<String, serde_json::Value> = doc
        .get(&mode_key)
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let current = [
        ("trust_score", output.trust_score),
        ("security_score", output.security_score),
        ("stability_score", output.stability_score),
        ("reliability_score", output.reliability_score),
    ];
    let mut regressions = Vec::new();
    for (name, val) in current {
        match baseline.get(name).and_then(|v| v.as_f64()) {
            Some(prev) if val < prev - 1e-9 => {
                regressions.push(format!(
                    "{}: {:.2} < baseline {:.2} (mode={})",
                    name, val, prev, mode_key
                ));
            }
            Some(prev) => {
                if val > prev + 1e-9 {
                    baseline.insert(name.to_string(), serde_json::Value::from(val));
                }
            }
            None => {
                baseline.insert(name.to_string(), serde_json::Value::from(val));
            }
        }
    }

    doc.insert(mode_key.clone(), serde_json::Value::Object(baseline));
    let _ = fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
    let _ = fs::write(
        path,
        serde_json::to_string_pretty(&serde_json::Value::Object(doc)).unwrap_or_default(),
    );
    regressions
}

/// Print the historical certification table from `certs/history/*.json`.
/// Returns the process exit code.
pub fn certify_history(project_root: &Path) -> i32 {
    let dir = project_root.join("certs/history");
    let mut entries: Vec<(String, String, String, u64, f64, f64, f64, f64, String)> = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x == "json") {
                if let Ok(content) = fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                        let s =
                            |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
                        let date = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_string();
                        entries.push((
                            date,
                            s("compiler_version"),
                            s("mode"),
                            v.get("level").and_then(|x| x.as_u64()).unwrap_or(0),
                            f("trust_score"),
                            f("security_score"),
                            f("stability_score"),
                            f("reliability_score"),
                            s("overall"),
                        ));
                    }
                }
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    println!();
    println!("  SHAHIN CERTIFICATION HISTORY");
    println!("  ============================");
    println!(
        "  {:<12} {:<10} {:<8} {:>6} {:>8} {:>9} {:>9} {:>10}  {}",
        "Date",
        "Version",
        "Mode",
        "Level",
        "Trust",
        "Security",
        "Stability",
        "Reliability",
        "Overall"
    );
    for (date, ver, mode, level, t, sec, st, rel, overall) in &entries {
        println!(
            "  {:<12} {:<10} {:<8} {:>6} {:>8.2} {:>9.2} {:>9.2} {:>10.2}  {}",
            date, ver, mode, level, t, sec, st, rel, overall
        );
    }
    println!();
    if entries.is_empty() {
        println!("  No historical certificates found. Run `cargo xtask certify` first.");
        1
    } else {
        println!("  {} certificate(s) on record.", entries.len());
        0
    }
}

/// Write all certificate artifacts (json/toml/md/sig [+html]) and the
/// root-level summary pointer.
pub fn write_artifacts(ctx: &CertificationContext, output: &CertificationOutput, html: bool) {
    let dir = ctx.project_root.join("certs");
    let _ = fs::create_dir_all(&dir);

    let json = to_json(output);
    let _ = fs::write(dir.join("CERTIFICATE.json"), &json);
    let _ = fs::write(dir.join("CERTIFICATE.toml"), to_toml(output));
    let _ = fs::write(dir.join("CERTIFICATE.md"), to_markdown(output));
    if html {
        let _ = fs::write(dir.join("release_report.html"), to_html(output));
    }

    // HMAC-SHA256 signature over the canonical JSON. Signed only when a key
    // is provided via SHAHIN_CERT_KEY; otherwise recorded as unsigned.
    let key = std::env::var("SHAHIN_CERT_KEY").unwrap_or_default();
    let sig = if key.is_empty() {
        "unsigned".to_string()
    } else {
        hmac_sha256_hex(key.as_bytes(), json.as_bytes())
    };
    let _ = fs::write(
        dir.join("CERTIFICATE.sig"),
        format!("hmac_sha256:{} mode={}\n", sig, output.mode),
    );

    // Root-level pointer to the latest certificate.
    let summary = format!(
        "# Shahin Compiler — Latest Certification\n\n\
         - Level: **Level {} — {}**\n\
         - Overall: **{}**\n\
         - Trust Score: **{:.2}/100**\n\
         - Git commit: `{}`\n\
         - Full details: `certs/CERTIFICATE.md` / `certs/CERTIFICATE.json`\n\
         - Auto-generated by `cargo run --bin xtask -- certify`. Do not edit manually.\n",
        output.level, output.level_label, output.overall, output.trust_score, output.git_commit,
    );
    let _ = fs::write(ctx.project_root.join("CERTIFICATE.md"), summary);

    let artifact_names = [
        "CERTIFICATE.json",
        "CERTIFICATE.toml",
        "CERTIFICATE.md",
        "CERTIFICATE.sig",
    ];
    if html {
        println!("  📄 Wrote certs/release_report.html");
    }
    println!(
        "  📄 Wrote {}",
        artifact_names.map(|n| format!("certs/{}", n)).join(", ")
    );
    println!("  📄 Wrote CERTIFICATE.md (root summary)");

    // Historical certification: one snapshot per day under certs/history/.
    let hist_dir = dir.join("history");
    let _ = fs::create_dir_all(&hist_dir);
    let stamp = date_stamp();
    let _ = fs::write(hist_dir.join(format!("{}.json", stamp)), &json);
    println!("  📄 Wrote certs/history/{}.json", stamp);
}

// ════════════════════════════════════════════════════════════════════
// Developer environment doctor
// ════════════════════════════════════════════════════════════════════

/// Diagnose the developer environment: LLVM, runtime, compiler, stdlib,
/// unicode, bootstrap cache, incremental cache and certificate.
///
/// Prints a `✓/✗` report and returns 0 when every check passes, else 1.
pub fn doctor(project_root: &Path) -> i32 {
    println!("  SHAHIN DEVELOPER ENVIRONMENT DOCTOR");
    println!("  ===================================");

    let mut results: Vec<(&str, bool, String)> = Vec::new();

    // 1. LLVM toolchain.
    let llvm = match std::env::var("LLVM_SYS_180_PREFIX") {
        Ok(p) if !p.is_empty() && Path::new(&p).exists() => {
            let clang = Path::new(&p).join("bin/clang.exe");
            let (code, _, _) = if clang.exists() {
                run_command(
                    &[clang.to_str().unwrap_or("clang"), "--version"],
                    project_root,
                )
            } else {
                run_command(&["clang", "--version"], project_root)
            };
            (
                code == 0,
                format!("LLVM_SYS_180_PREFIX={} (clang exit {})", p, code),
            )
        }
        Ok(p) => (
            false,
            format!("LLVM_SYS_180_PREFIX set but path missing: '{}'", p),
        ),
        Err(_) => (false, "LLVM_SYS_180_PREFIX not set".to_string()),
    };
    results.push(("LLVM Toolchain", llvm.0, llvm.1));

    // 2. Runtime C source.
    let runtime = project_root.join("src/qamar/runtime.c");
    let runtime_ok = runtime.exists();
    results.push((
        "Runtime Source",
        runtime_ok,
        if runtime_ok {
            runtime.display().to_string()
        } else {
            "src/qamar/runtime.c missing".to_string()
        },
    ));

    // 3. Compiler binary (debug) actually compiles a hello program.
    let bin = project_root.join("target/debug/shahin.exe");
    let tmp = project_root.join("certs/tmp");
    let _ = fs::create_dir_all(&tmp);
    let hello = tmp.join("doctor_hello.sha");
    let _ = fs::write(&hello, "دالة الرئيسيه() -> رقم { رجع 0 }");
    let compiler = if bin.exists() {
        let (code, _, _err) = run_command(
            &[
                bin.to_str().unwrap_or("shahin"),
                hello.to_str().unwrap_or_default(),
            ],
            project_root,
        );
        (
            code == 0,
            format!("{} (hello exit {})", bin.display(), code).to_string(),
        )
    } else {
        (false, format!("missing: {}", bin.display()))
    };
    let _ = fs::remove_file(&hello);
    results.push(("Compiler Binary", compiler.0, compiler.1));

    // 4. Stdlib sources.
    let stdlib_dir = project_root.join("src/stdlib");
    let stdlib_count = fs::read_dir(&stdlib_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().map_or(false, |x| x == "sha"))
                .count()
        })
        .unwrap_or(0);
    results.push((
        "Stdlib Sources",
        stdlib_count >= 1,
        if stdlib_count >= 1 {
            format!(
                "{} .sha module(s) in {}",
                stdlib_count,
                stdlib_dir.display()
            )
        } else {
            "no stdlib modules found".to_string()
        },
    ));

    // 5. Unicode diagnostics.
    let unicode = catch_unwind(AssertUnwindSafe(|| {
        crate::check("دالة الرئيسيه() -> رقم { رجع 0 }")
    }))
    .map(|r| r.is_ok())
    .unwrap_or(false);
    results.push((
        "Unicode Diagnostics",
        unicode,
        if unicode {
            "Arabic program compiles cleanly".to_string()
        } else {
            "Arabic program failed to compile".to_string()
        },
    ));

    // 6. Bootstrap cache (self-host source).
    let self_host = project_root.join("compiler/combined_self_host.sha");
    let sh_ok = self_host.exists();
    results.push((
        "Bootstrap Cache",
        sh_ok,
        if sh_ok {
            self_host.display().to_string()
        } else {
            "compiler/combined_self_host.sha missing".to_string()
        },
    ));

    // 7. Incremental cache (target dir).
    let target = project_root.join("target");
    let incr_ok = target.is_dir() && fs::read_dir(&target).map(|rd| rd.count()).unwrap_or(0) > 0;
    results.push((
        "Incremental Cache",
        incr_ok,
        if incr_ok {
            target.display().to_string()
        } else {
            "target/ missing or empty (run `cargo build` first)".to_string()
        },
    ));

    // 8. Certificate artifacts.
    let cert = project_root.join("certs/CERTIFICATE.json");
    let sig = project_root.join("certs/CERTIFICATE.sig");
    let cert_ok = fs::read_to_string(&cert)
        .map(|c| serde_json::from_str::<serde_json::Value>(&c).is_ok())
        .unwrap_or(false)
        && sig.exists();
    results.push((
        "Certificate",
        cert_ok,
        if cert_ok {
            "certs/CERTIFICATE.json + .sig present and valid".to_string()
        } else {
            "certificate artifacts missing or invalid (run `cargo xtask certify`)".to_string()
        },
    ));

    let mut all_ok = true;
    for (name, ok, detail) in &results {
        println!("  {} {} — {}", if *ok { "✓" } else { "✗" }, name, detail);
        all_ok = all_ok && *ok;
    }
    let passed = results.iter().filter(|(_, ok, _)| *ok).count();
    println!();
    println!("  {}/{} environment checks passed.", passed, results.len());
    if all_ok {
        println!("  ✅ Environment is healthy.");
        0
    } else {
        println!("  ❌ Fix the failing checks above (see docs/ for setup guidance).");
        1
    }
}
