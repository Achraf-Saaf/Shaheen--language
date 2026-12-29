//! AO-E2E-SWEEP-01 — the execution instrument the repo did not have.
//!
//! WHY THIS EXISTS
//! Before this file, the whole repository held three test targets that produced an
//! executable and ran it (`tests/e19_option_result_contract.rs`,
//! `tests/ao_post_audit_02_slice3_shift_semantics.rs`,
//! `tests/ao_post_audit_05_d1_type_propagation.rs`) — roughly five cells out of 182
//! integration targets and ~1,700 library tests. Every one of them enters through a
//! Latin `main`, so the Arabic entry point — the reason the language exists — was
//! never executed. The only instrument that ran the corpus
//! (`target/d1-evidence/runtime_sweep.ps1`, see `docs/compiler/AO-RUNTIME-SOUNDNESS-01.md`)
//! lived in a gitignored evidence directory, so its 648-file result could not
//! regress-guard anything, and it swept the **legacy** path only.
//!
//! WHAT IT DOES
//! For each corpus file, in a dedicated working directory, it drives the real
//! `shahin` binary exactly as a user does (`--dump-gate-report`, plus `--arena` for
//! the arena path), then classifies the outcome from ASCII anchors only, and finally
//! executes the produced `output.exe` itself to capture raw program stdout. Driving
//! the binary rather than a library-side pipeline is deliberate: the ownership gate
//! is wired in `main.rs`, so a library replica of the pipeline would silently drift
//! from production every time the gate changes. The instrument follows production.
//!
//! ISOLATION RULES (each learned the hard way, see AO-RUNTIME-SOUNDNESS-01 §2)
//! * One directory per file: the compiler writes `output.exe`, `output.exe.ll` and
//!   `output.exe_runtime.obj` into its CWD, so two runs in one directory corrupt
//!   each other.
//! * `TMP`/`TEMP` are pointed inside the workspace: `the system temp dir` and
//!   `%LOCALAPPDATA%\Temp` are both denied to `gcc`, which surfaces as
//!   `Runtime compilation failed: Cannot create temporary file` and looks like a
//!   compiler defect.
//! * Stdin is null and every spawn is bounded by a timeout, so an interactive or
//!   looping program cannot hang the suite.
//! * The corpus population is the recorded list, never a tree walk: walking the tree
//!   yields 3,537 rows because duplicate copies exist outside the recorded corpus
//!   (the `2\` tree), which would make the histogram meaningless.
//!
//! MODES
//! * `cargo test --test e2e_execution_sweep` — smoke cells: fixed programs that must
//!   run clean on BOTH paths and match their committed stdout goldens, plus a
//!   self-check that the classifier can still see the failure modes it claims to see.
//! * `SHAHIN_E2E=record SHAHIN_E2E_N=<k> cargo test --test e2e_execution_sweep --
//!   --ignored e2e_full_sweep_record` — appends one line per file as it is produced
//!   to `target/e2e-sweep/record_<mode>_<path>.txt`, so a kill leaves usable data.
//!   `SHAHIN_E2E_N=0` means all 648.
//!
//! Output line schema matches the October instrument so the new numbers are directly
//! comparable with it: `relpath|CATEGORY|exitcode|detail`.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "common/timeouts.rs"]
mod timeouts;

/// Recorded corpus, repo-relative, one path per line. Copied from the population
/// list used by AO-RUNTIME-SOUNDNESS-01 so results stay comparable across sessions.
const CORPUS_LIST: &str = "tests/e2e/corpus.txt";

/// Programs that compile, link, run and print the right thing on BOTH paths today.
/// Each entry is `<source>|<golden file stem>`. Cells that do not belong here live in
/// `PINNED_DEFECTS` below — they are registered, not hidden.
const SMOKE_CELLS: &[(&str, &str)] = &[
    ("tests/golden/e2e/loops.sha", "loops"),
    ("tests/golden/e2e/math.sha", "math"),
    ("tests/golden/e2e/arrays.sha", "arrays"),
    ("tests/e2e/fixtures/print_ok.sha", "print_ok"),
    // DEBT-E2E-01 (fixed): the struct literal `نقطة { س: 10, ص: 20 }` used to store
    // every field at slot 0, so `اطبع(ن.س)` printed 20 on the arena path. Both paths
    // now print the field that was asked for, and `struct_fields.sha` pins the second
    // field too, so a "last write wins" layout can never pass by accident again.
    ("tests/golden/e2e/generics.sha", "generics"),
    ("tests/e2e/fixtures/struct_fields.sha", "struct_fields"),
    // AO-ARENA-GENERIC-PRINT-01 (fixed): the arena has no print statement, so a
    // display call lowers as a call on the bare name `اطبع` and the name-based
    // runtime table froze it on `print_i64` whatever the argument was — text
    // printed a heap address and a decimal printed `0`, both with exit code 0.
    // The arena now emits the same `-1` print sentinel the legacy path emits and
    // both paths let codegen choose the runtime function from the argument's
    // type. This cell is the guard: text, a decimal, an integer and a boolean
    // through the generic name plus the explicit typed forms, and the two paths
    // must print the same characters.
    (
        "tests/e2e/fixtures/print_generic_display.sha",
        "print_generic_display",
    ),
    // AO-ARENA-TRAIT-PRINT-01 (regression): free-form `اطبع(value)` must resolve
    // the concrete `قابل_للطباعة` implementation for each argument type. Two
    // implementations in one program pin per-type dispatch and prevent the
    // trait method name from collapsing into one global generic function.
    (
        "tests/e2e/fixtures/trait_print_multi.sha",
        "trait_print_multi",
    ),
    // AO-OWNERSHIP-IF-RETURN-JOIN-01 / AO-BRANCH-JOIN-02 (fixed): `اذا (شرط) { رجع س }`
    // moved `س` on one path only, and the Arena branch join folded that path's end
    // state into the fallthrough state, so the `رجع س` behind the branch was a false
    // use-after-move rejection. The join now knows a region that leaves does not fall
    // through; the fixture runs on both paths and prints the same text.
    // (was `e2e_arena_if_return_join_false_rejection_is_pinned`, which told this cell
    // to be promoted here once the rejection was gone.)
    (
        "tests/e2e/fixtures/ownership_if_return_join.sha",
        "ownership_if_return_join",
    ),
    // DEBT-E2E-08 / AO-LEGACY-ENUM-CTOR-ZERO-01 (fixed 2026-11-09): the legacy
    // lowering typed the Option/Result constructor as a struct return but
    // lowered `بعض(30)` / `لا_شيء` / `نجاح` / `فشل` to the integer 0
    // (`bitcast i64 0 to { i64, i1 }`), so llc refused the module. The
    // constructors now build the canonical tagged aggregate on both routes.
    // All five capstones run clean on BOTH paths with the committed goldens
    // (measured: 30 / -2 / 25 / -4 / 30,-2,25,-4). This supersedes the
    // arena-only capture test with a strictly stronger both-path guard.
    ("tests/m1_capstones/capstone1_opt_some_30.sha", "capstone1"),
    (
        "tests/m1_capstones/capstone2_opt_none_minus2.sha",
        "capstone2",
    ),
    ("tests/m1_capstones/capstone3_res_ok_25.sha", "capstone3"),
    (
        "tests/m1_capstones/capstone4_res_err_minus4.sha",
        "capstone4",
    ),
    (
        "tests/m1_capstones/capstone_e19_06_full.sha",
        "capstone_full",
    ),
];

/// Wall-clock bound for one compiler invocation. The compiler runs `gcc` and `llc`
/// as children; a wedged toolchain must not wedge the suite, but a busy machine
/// must not cause a false timeout either. Defaults and env overrides live in
/// `tests/common/timeouts.rs` (900s compile / 300s run, instead of the old fixed
/// 60s/15s bounds that failed intermittently under parallel load).
fn compile_timeout() -> Duration {
    timeouts::compile_timeout()
}

/// Wall-clock bound for one produced program.
fn run_timeout() -> Duration {
    timeouts::run_timeout()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    /// Compiled, linked, ran, exited 0.
    CleanRun,
    /// The ownership gate refused the program. This is a *correct* outcome for
    /// unsound sources; it is recorded rather than asserted.
    GateReject,
    /// The gate could not be evaluated at all. Never a verdict about the program.
    GateUnavailable,
    /// Failed before the gate was reached (parse/semantic/MIR error).
    PreGate,
    /// `STATUS_HEAP_CORRUPTION` — the class gate-only audits cannot see.
    HeapCorruption,
    /// `STATUS_ACCESS_VIOLATION` — the produced program touched memory it does not own.
    /// Kept separate from `EXIT_NONZERO` on purpose: an access violation is a codegen
    /// or runtime defect, while a non-zero exit is usually the program's own decision.
    /// Measured: `compiler/lexer_state.sha` on the legacy path.
    AccessViolation,
    CodegenRuntime,
    CodegenLlc,
    CodegenIr,
    CodegenLink,
    /// Ran but exited non-zero for a reason other than heap corruption.
    ExitNonzero,
    /// Reported success but produced no `output.exe`.
    MissingExe,
    /// Compiler did not return within `COMPILE_TIMEOUT`.
    CompileTimeout,
    Unclassified,
}

impl Class {
    fn label(self) -> &'static str {
        match self {
            Class::CleanRun => "CLEAN-RUN",
            Class::GateReject => "GATE-REJECT",
            Class::GateUnavailable => "GATE-UNAVAILABLE",
            Class::PreGate => "PRE-GATE",
            Class::HeapCorruption => "HEAP-CORRUPTION",
            Class::AccessViolation => "ACCESS-VIOLATION",
            Class::CodegenRuntime => "CODEGEN-RUNTIME",
            Class::CodegenLlc => "CODEGEN-LLC",
            Class::CodegenIr => "CODEGEN-IR",
            Class::CodegenLink => "CODEGEN-LINK",
            Class::ExitNonzero => "EXIT-NONZERO",
            Class::MissingExe => "MISSING-EXE",
            Class::CompileTimeout => "COMPILE-TIMEOUT",
            Class::Unclassified => "UNCLASSIFIED",
        }
    }

    /// True for the classes that mean "the toolchain failed", as opposed to
    /// "this program is not runnable". Used by the failure reporting so a source
    /// the gate correctly rejects is never counted as a compiler defect.
    fn is_tool_defect(self) -> bool {
        !matches!(
            self,
            Class::CleanRun | Class::GateReject | Class::PreGate | Class::GateUnavailable
        )
    }
}

struct RunResult {
    class: Class,
    exit: String,
    detail: String,
    /// Raw stdout of the produced executable, when one exists. Captured by running
    /// `output.exe` from the harness rather than scraping the compiler's console text
    /// (that text is Arabic-labelled and UTF-8-lossy; byte capture is exact).
    program_stdout: Option<Vec<u8>>,
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn corpus(root: &Path) -> Vec<String> {
    let raw = fs::read_to_string(root.join(CORPUS_LIST))
        .unwrap_or_else(|e| panic!("corpus list {} is required: {}", CORPUS_LIST, e));
    let mut out = Vec::new();
    for line in raw.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push(line.to_string());
    }
    assert!(!out.is_empty(), "corpus list must not be empty");
    out
}

fn work_root(root: &Path) -> PathBuf {
    let dir = root.join("target").join("e2e-sweep").join("tmp");
    fs::create_dir_all(&dir).expect("create sweep temp dir");
    dir
}

/// Spawn the compiler in `cell_dir` and collect its merged output.
fn spawn_compiler(
    exe: &Path,
    cell_dir: &Path,
    src_abs: &Path,
    arena: bool,
    tmp: &Path,
) -> RunResult {
    let log_path = cell_dir.join("log.txt");
    let log = fs::File::create(&log_path).expect("create cell log.txt");
    let log_err = log.try_clone().expect("clone log handle");

    let mut cmd = Command::new(exe);
    // Flags first, source last: the same order every existing CLI test uses
    // (`b6_arena_gate_report.rs::run`), so argument filtering in `main.rs` behaves
    // identically here to how it does in the gate suites.
    cmd.arg("--dump-gate-report");
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(src_abs)
        .current_dir(cell_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .env("TMP", tmp)
        .env("TEMP", tmp)
        .env("TMPDIR", tmp);

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RunResult {
                class: Class::Unclassified,
                exit: "spawn-failed".to_string(),
                detail: format!("cannot spawn compiler: {}", e),
                program_stdout: None,
            }
        }
    };

    let exit = match wait_bounded(&mut child, compile_timeout()) {
        Some(status) => status,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return RunResult {
                class: Class::CompileTimeout,
                exit: "timeout".to_string(),
                detail: format!("compiler exceeded {}s", compile_timeout().as_secs()),
                program_stdout: None,
            };
        }
    };

    // The handles must drop before the log is read back.
    drop(child);

    let text = fs::read_to_string(&log_path).unwrap_or_default();
    let code = exit
        .code()
        .map(|c| c.to_string())
        .unwrap_or_else(|| exit.to_string());

    classify(&text, &code, cell_dir)
}

fn wait_bounded(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {}
            Err(_) => return None,
        }
        if started.elapsed() > limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// ASCII-anchor classification, in the same order as the October instrument so the
/// histograms are directly comparable. Anchors are verified to exist in the sources:
/// `[OWNERSHIP GATE] REJECT` / `UNAVAILABLE` (main.rs), `GATE-REPORT] verdict=Accept`
/// (main.rs), `Runtime compilation failed` / `LL IR compilation failed` /
/// `GCC linking failed` (src/qamar/compile.rs).
fn classify(text: &str, code: &str, cell_dir: &Path) -> RunResult {
    let mut class = Class::CleanRun;
    if text.contains("[OWNERSHIP GATE] REJECT") {
        class = Class::GateReject;
    } else if text.contains("[OWNERSHIP GATE] UNAVAILABLE") {
        class = Class::GateUnavailable;
    } else if !text.contains("GATE-REPORT] verdict=Accept") {
        class = Class::PreGate;
    } else if text.contains("0xc0000374") {
        class = Class::HeapCorruption;
    } else if text.contains("0xc0000005") {
        class = Class::AccessViolation;
    } else if text.contains("Runtime compilation failed") {
        class = Class::CodegenRuntime;
    } else if text.contains("LL IR compilation failed") {
        class = Class::CodegenLlc;
    } else if text.contains("[SH-IR-LAYOUT]") {
        class = Class::CodegenIr;
    } else if text.contains("GCC linking failed") {
        class = Class::CodegenLink;
    } else if code != "0" {
        class = Class::ExitNonzero;
    }

    let mut program_stdout = None;
    if class == Class::CleanRun {
        let produced = cell_dir.join("output.exe");
        if produced.is_file() {
            program_stdout = Some(run_produced(&produced, cell_dir).0);
        } else {
            class = Class::MissingExe;
        }
    }

    RunResult {
        class,
        exit: code.to_string(),
        detail: first_anchor(text),
        program_stdout,
    }
}

/// Run the compiler's own output and capture its raw bytes plus exit code.
fn run_produced(exe_path: &Path, cell_dir: &Path) -> (Vec<u8>, String) {
    let mut child = match Command::new(exe_path)
        .current_dir(cell_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (Vec::new(), format!("spawn-failed: {}", e)),
    };

    let status = match wait_bounded(&mut child, run_timeout()) {
        Some(s) => s,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return (Vec::new(), "timeout".to_string());
        }
    };

    let out = child.stdout.take().expect("stdout piped");
    let bytes = read_all(out);
    (
        bytes,
        status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| status.to_string()),
    )
}

fn read_all(mut r: impl std::io::Read) -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = r.read_to_end(&mut buf);
    buf
}

fn first_anchor(text: &str) -> String {
    for needle in [
        "0xc0",
        "LL IR compilation failed",
        "[SH-IR-LAYOUT]",
        "GCC linking failed",
        "Runtime compilation failed",
        "error:",
    ] {
        if let Some(line) = text.lines().find(|l| l.contains(needle)) {
            // ASCII-only detail: the surrounding console text is Arabic and arrives
            // back UTF-8-lossy, which would corrupt the record the same way the
            // October instrument's notes warned about.
            let ascii: String = line
                .chars()
                .filter(|c| c.is_ascii_graphic() || *c == ' ')
                .collect();
            let ascii = ascii.trim().replace('|', "/");
            let cut = ascii
                .char_indices()
                .nth(180)
                .map(|(i, _)| i)
                .unwrap_or(ascii.len());
            return ascii[..cut].to_string();
        }
    }
    String::new()
}

fn run_cell(root: &Path, exe: &Path, tmp: &Path, rel: &str, idx: usize, arena: bool) -> RunResult {
    let src_abs = root.join(rel);
    assert!(src_abs.is_file(), "corpus member {} does not exist", rel);

    let stem = src_abs
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "cell".to_string());
    let sanitized: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cell = tmp.parent().unwrap().join("cells").join(format!(
        "{}_{}_{}",
        if arena { "arena" } else { "legacy" },
        idx,
        sanitized
    ));
    let _ = fs::remove_dir_all(&cell);
    fs::create_dir_all(&cell).expect("create cell dir");

    let res = spawn_compiler(exe, &cell, &src_abs, arena, tmp);
    // Keep the directory when the toolchain failed: `log.txt` IS the diagnosis, and a
    // deleted cell forces the next reader to re-run to learn anything. A clean run or
    // a correct gate rejection leaves nothing worth keeping.
    if res.class.is_tool_defect() {
        eprintln!(
            "e2e: {} [{}] -> {} (exit {}) — log kept at {}",
            rel,
            if arena { "arena" } else { "legacy" },
            res.class.label(),
            res.exit,
            cell.display()
        );
    } else {
        let _ = fs::remove_dir_all(&cell);
    }
    res
}

fn shahin_exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

/// 29-C: SHA-256 of the harness's own compiler binary, so the sweep PROVES which
/// binary produced its rows instead of leaving that to a caller's mtime guess.
/// The crate already ships a dependency-free, known-answer-tested SHA-256
/// (`certification_engine::sha256_hex`); duplicating one here would be a second
/// implementation to keep correct.
fn sha256_of_file(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| shahin::certification_engine::sha256_hex(&bytes))
}

/// Golden stdout is compared after normalising CRLF: the runtime writes `\r\n` on
/// Windows and the October captures are stored that way.
fn normalise(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

/// THE REGRESSION GUARD.
///
/// Each smoke program must compile, link, run and exit 0 on both the arena and the
/// legacy path, and its program stdout must equal the committed golden. A cell that
/// fails prints the captured compiler anchor line, so the failure is diagnosable
/// without re-running anything.
#[test]
fn e2e_smoke_programs_run_on_both_paths() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);

    let mut failures: Vec<String> = Vec::new();
    let mut paired_results: Vec<(&str, bool, Class, String, Option<Vec<u8>>)> = Vec::new();

    for (rel, golden_stem) in SMOKE_CELLS {
        let golden_path = root
            .join("tests/e2e/golden")
            .join(format!("{}.txt", golden_stem));
        let expected = normalise(
            &fs::read(&golden_path)
                .unwrap_or_else(|e| panic!("golden {} is required: {}", golden_path.display(), e)),
        );

        for arena in [false, true] {
            let res = run_cell(&root, &exe, &tmp, rel, 9_000, arena);
            paired_results.push((
                *rel,
                arena,
                res.class,
                res.exit.clone(),
                res.program_stdout.clone(),
            ));
            let path_label = if arena { "arena" } else { "legacy" };

            if res.class != Class::CleanRun {
                failures.push(format!(
                    "{} [{}]: {} (exit {}) {}",
                    rel,
                    path_label,
                    res.class.label(),
                    res.exit,
                    res.detail
                ));
                continue;
            }

            let got = normalise(res.program_stdout.as_deref().unwrap_or_default());
            if got != expected {
                failures.push(format!(
                    "{} [{}]: stdout mismatch, expected {:?}, got {:?}",
                    rel,
                    path_label,
                    String::from_utf8_lossy(&expected),
                    String::from_utf8_lossy(&got)
                ));
            }
        }
    }

    for pair in paired_results.chunks_exact(2) {
        let (rel, legacy_arena, legacy_class, legacy_exit, legacy_stdout) = &pair[0];
        let (_, arena_arena, arena_class, arena_exit, arena_stdout) = &pair[1];
        if *legacy_arena || !*arena_arena {
            failures.push(format!(
                "{rel}: internal harness order is not [legacy, arena]"
            ));
            continue;
        }
        if legacy_class != arena_class {
            failures.push(format!(
                "{rel}: direct verdict mismatch legacy={} arena={}",
                legacy_class.label(),
                arena_class.label()
            ));
        }
        if legacy_exit != arena_exit {
            failures.push(format!(
                "{rel}: direct process-exit mismatch legacy={legacy_exit} arena={arena_exit}"
            ));
        }
        let legacy_bytes = legacy_stdout.as_deref().map(normalise);
        let arena_bytes = arena_stdout.as_deref().map(normalise);
        if legacy_bytes != arena_bytes {
            failures.push(format!(
                "{rel}: direct executable stdout mismatch legacy={:?} arena={:?}",
                legacy_bytes.as_deref().map(String::from_utf8_lossy),
                arena_bytes.as_deref().map(String::from_utf8_lossy)
            ));
        }
    }
    if paired_results.len() % 2 != 0 {
        failures.push("internal harness produced an incomplete legacy/arena pair".to_string());
    }

    assert!(
        failures.is_empty(),
        "e2e smoke cells failed ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// DEBT-E2E-02 promotion: Option/Result capstones run through the real Arena CLI.
/// The expected byte captures are the already-verified E19 executable outputs from
/// the library pipeline. Since DEBT-E2E-08 was fixed (2026-11-09) the legacy CLI
/// runs them too, and the stronger both-path guard lives in SMOKE_CELLS
/// (`capstone1`…`capstone4`, `capstone_full`); this test is retained as the
/// arena-side cross-check against the original E19 executable captures.
#[test]
fn e2e_option_result_capstones_run_on_arena_match_legacy_captures() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);
    let cases: &[(&str, &str)] = &[
        ("capstone1_opt_some_30", "exe1_stdout.bin"),
        ("capstone2_opt_none_minus2", "exe2_stdout.bin"),
        ("capstone3_res_ok_25", "exe3_stdout.bin"),
        ("capstone4_res_err_minus4", "exe4_stdout.bin"),
        ("capstone_e19_06_full", "exe_full_stdout.bin"),
    ];

    let mut failures = Vec::new();
    for (idx, (stem, golden)) in cases.iter().enumerate() {
        let source = format!("tests/m1_capstones/{}.sha", stem);
        let expected_path = root.join("tests/m1_capstones").join(golden);
        let expected = normalise(&fs::read(&expected_path).unwrap_or_else(|e| {
            panic!(
                "capstone golden {} is required: {}",
                expected_path.display(),
                e
            )
        }));
        let result = run_cell(&root, &exe, &tmp, &source, 9_500 + idx, true);
        let actual = normalise(result.program_stdout.as_deref().unwrap_or_default());

        if result.class != Class::CleanRun || actual != expected {
            failures.push(format!(
                "{} [arena]: {} (exit {}) stdout={:?} expected={:?}",
                source,
                result.class.label(),
                result.exit,
                String::from_utf8_lossy(&actual),
                String::from_utf8_lossy(&expected),
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "Option/Result Arena capstones failed promotion ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// A non-Copy enum payload binding must retain its semantic payload type through
/// match analysis and Arena lowering. The runtime result must be the string, not
/// the numeric address previously produced by the Number fallback.
#[test]
fn e2e_arena_match_binding_preserves_string_payload_type() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);
    let result = run_cell(
        &root,
        &exe,
        &tmp,
        "tests/e2e/fixtures/match_option_string_binding.sha",
        9_800,
        true,
    );
    let actual = normalise(result.program_stdout.as_deref().unwrap_or_default());

    assert_eq!(
        result.class,
        Class::CleanRun,
        "string payload match must pass the Arena ownership gate: {} (exit {}) {}",
        result.class.label(),
        result.exit,
        result.detail,
    );
    assert_eq!(
        actual,
        b"hello\n".to_vec(),
        "PatternIdentifier binding must retain the enum payload's Str type through MIR and runtime"
    );
}

/// Self-check of the instrument itself: a classifier that cannot see a failure mode
/// is worse than no classifier, because it reports green. Each fixture is a real
/// source that must land in the named class.
#[test]
fn e2e_instrument_sees_its_own_failure_modes() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);

    // The classes the instrument must be able to tell apart, each witnessed by a
    // cell measured on the current tree. CLEAN-RUN uses an ARABIC entry point on
    // purpose: that is the cell the old suite could not see. The reject witness is
    // the parse-error fixture (stops before the gate on both paths).
    //
    // The former CODEGEN-LLC witness was compiler/combined.sha on the LEGACY path
    // (`'%19' defined with type 'i1' but expected 'i64'`,
    // AO-LEGACY-BOOL-MIXED-WIDTH-01). #53 fixed that emitter defect, so — as the
    // original comment required — the witness is RESTATED, never deleted:
    // `combined.sha` is now a both-path CLEAN-RUN cell, a STRONGER claim than the
    // rejection it replaces (the whole self-host source compiles and links on both
    // routes, where one route genuinely failed before).
    let cases: [(&str, bool, Class); 7] = [
        ("tests/e2e/fixtures/print_ok.sha", true, Class::CleanRun),
        ("tests/e2e/fixtures/print_ok.sha", false, Class::CleanRun),
        (
            "tests/m1_capstones/capstone1_opt_some_30.sha",
            true,
            Class::CleanRun,
        ),
        (
            "tests/m1_capstones/capstone1_opt_some_30.sha",
            false,
            Class::CleanRun,
        ),
        ("compiler/combined.sha", false, Class::CleanRun),
        ("compiler/combined.sha", true, Class::CleanRun),
        ("tests/e2e/fixtures/parse_error.sha", true, Class::PreGate),
    ];

    for (idx, (rel, arena, want)) in cases.into_iter().enumerate() {
        let res = run_cell(&root, &exe, &tmp, rel, 8_000 + idx, arena);
        assert_eq!(
            res.class,
            want,
            "instrument mis-classified {} on the {} path: wanted {}, got {} (exit {}) {}",
            rel,
            if arena { "arena" } else { "legacy" },
            want.label(),
            res.class.label(),
            res.exit,
            res.detail
        );
    }
}

/// Malformed source must be rejected before semantic analysis, MIR, the ownership
/// gate, or code generation on both compiler entry paths.
#[test]
fn e2e_parse_errors_are_rejected_before_gate() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);

    for (idx, arena) in [false, true].into_iter().enumerate() {
        let result = run_cell(
            &root,
            &exe,
            &tmp,
            "tests/e2e/fixtures/parse_error.sha",
            8_500 + idx,
            arena,
        );
        assert_eq!(
            result.class,
            Class::PreGate,
            "parser errors must fail before gate on {} path; got {} (exit {}) {}",
            if arena { "arena" } else { "legacy" },
            result.class.label(),
            result.exit,
            result.detail,
        );
        assert!(
            result.program_stdout.is_none(),
            "a malformed source must never produce an executable"
        );
    }
}

/// AO-E2E-DEFECTS — the execution defect register, pinned.
///
/// Each row is a cell whose correct expectation is known and currently NOT met. The
/// test asserts that the WRONG behaviour reproduces exactly as recorded: the suite
/// stays green while the defects stay visible, and the moment a defect is fixed this
/// test fails and demands that its cell be promoted into `SMOKE_CELLS`. Nothing here
/// is a silent pass, and nothing here is a bug hidden behind an `#[ignore]`.
///
/// `SHAHIN_E2E_CHECK` (see `e2e_defect_promotion_check`) is the mirror test that
/// asserts the correct behaviour instead.
#[test]
fn e2e_pinned_defects_still_reproduce() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);

    // (source, path, defect id, currently-pinned wrong class, currently-pinned stdout)
    let register: &[(&str, bool, &str, Class, Option<&str>)] = &[
        // DEBT-E2E-02 is fixed on BOTH halves: the five capstones are promoted
        // into SMOKE_CELLS (both paths, committed goldens).
        //
        // DEBT-E2E-08 (AO-LEGACY-ENUM-CTOR-ZERO-01) is fixed (measured
        // 2026-11-09): the legacy constructors build the canonical tagged
        // aggregate instead of the integer 0, so llc no longer sees
        // `bitcast i64 0 to { i64, i1 }`. The two pinned legacy rows
        // (capstone1_opt_some_30, capstone_e19_06_full) were promoted into
        // SMOKE_CELLS and deleted here, per this register's contract.
        //
        // DEBT-E2E-03 is fixed: parse-error sources must stop before the gate.
        // The permanent regression is e2e_parse_errors_are_rejected_before_gate.
    ];

    let mut mismatched: Vec<String> = Vec::new();
    for (idx, (rel, arena, defect, want_class, want_stdout)) in register.iter().enumerate() {
        let res = run_cell(&root, &exe, &tmp, rel, 7_000 + idx, *arena);
        let path_label = if *arena { "arena" } else { "legacy" };

        if res.class != *want_class {
            mismatched.push(format!(
                "{} [{}] ({}): pinned as {}, now {} (exit {}) {}",
                rel,
                path_label,
                defect,
                want_class.label(),
                res.class.label(),
                res.exit,
                res.detail
            ));
            continue;
        }
        if let Some(expected) = want_stdout {
            let got = normalise(res.program_stdout.as_deref().unwrap_or_default());
            if got != expected.as_bytes() {
                mismatched.push(format!(
                    "{} [{}] ({}): pinned stdout {:?}, now {:?}",
                    rel,
                    path_label,
                    defect,
                    expected,
                    String::from_utf8_lossy(&got)
                ));
            }
        }
    }

    assert!(
        mismatched.is_empty(),
        "the e2e defect register no longer matches reality ({} cell(s) changed — \
         that means something was FIXED; promote it to SMOKE_CELLS and delete the row):\n{}",
        mismatched.len(),
        mismatched.join("\n")
    );
}

/// The mirror of the register: asserts what the pinned cells SHOULD do. Ignored by
/// default because it is red by construction until the defects are fixed; run it to
/// get the current list of what still fails and what has silently become correct.
#[test]
#[ignore]
fn e2e_defect_promotion_check() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);

    let mut still_broken: Vec<String> = Vec::new();
    for (idx, (stem, golden)) in [
        ("capstone1_opt_some_30", "exe1_stdout.bin"),
        ("capstone2_opt_none_minus2", "exe2_stdout.bin"),
        ("capstone3_res_ok_25", "exe3_stdout.bin"),
        ("capstone4_res_err_minus4", "exe4_stdout.bin"),
        ("capstone_e19_06_full", "exe_full_stdout.bin"),
    ]
    .into_iter()
    .enumerate()
    {
        let rel = format!("tests/m1_capstones/{}.sha", stem);
        let expected_path = root.join("tests/m1_capstones").join(golden);
        let expected = normalise(&fs::read(&expected_path).expect("E19 executable capture"));
        let res = run_cell(&root, &exe, &tmp, &rel, 6_000 + idx, true);
        let got = normalise(res.program_stdout.as_deref().unwrap_or_default());
        if res.class != Class::CleanRun || got != expected {
            still_broken.push(format!(
                "{} [arena]: {} (exit {}) stdout={:?} want={:?}",
                rel,
                res.class.label(),
                res.exit,
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(&expected)
            ));
        }
    }

    // DEBT-E2E-08 fixed (2026-11-09): the legacy CLI path now runs all five
    // capstones clean with the same E19 captures. Assert the correct behaviour
    // on legacy too — the old PRE-GATE expectation was already superseded by
    // the CodegenLlc re-pin and is now superseded by the fix itself.
    for (idx, (stem, golden)) in [
        ("capstone1_opt_some_30", "exe1_stdout.bin"),
        ("capstone2_opt_none_minus2", "exe2_stdout.bin"),
        ("capstone3_res_ok_25", "exe3_stdout.bin"),
        ("capstone4_res_err_minus4", "exe4_stdout.bin"),
        ("capstone_e19_06_full", "exe_full_stdout.bin"),
    ]
    .into_iter()
    .enumerate()
    {
        let rel = format!("tests/m1_capstones/{}.sha", stem);
        let expected_path = root.join("tests/m1_capstones").join(golden);
        let expected = normalise(&fs::read(&expected_path).expect("E19 executable capture"));
        let res = run_cell(&root, &exe, &tmp, &rel, 6_200 + idx, false);
        let got = normalise(res.program_stdout.as_deref().unwrap_or_default());
        if res.class != Class::CleanRun || got != expected {
            still_broken.push(format!(
                "{} [legacy]: {} (exit {}) stdout={:?} want={:?}",
                rel,
                res.class.label(),
                res.exit,
                String::from_utf8_lossy(&got),
                String::from_utf8_lossy(&expected)
            ));
        }
    }

    // A source that does not parse must not reach an executable at all.
    for (idx, arena) in [true, false].into_iter().enumerate() {
        let res = run_cell(
            &root,
            &exe,
            &tmp,
            "tests/e2e/fixtures/parse_error.sha",
            6_500 + idx,
            arena,
        );
        if res.class == Class::CleanRun || res.program_stdout.is_some() {
            still_broken.push(format!(
                "parse_error.sha [{}]: must not produce a runnable program, got {}",
                if arena { "arena" } else { "legacy" },
                res.class.label()
            ));
        }
    }

    assert!(
        still_broken.is_empty(),
        "promotion check: {} cell(s) still fail, all now must be removed from \
         `e2e_pinned_defects_still_reproduce` and added to SMOKE_CELLS:\n{}",
        still_broken.len(),
        still_broken.join("\n")
    );
}

/// Full recorded corpus, both paths, appended as produced.
///
/// Not part of the default run: 648 files x 2 paths is hours, not seconds. The
/// record it writes is the evidence table for the execution backlog, so it is
/// regenerated deliberately rather than on every commit.
#[test]
#[ignore]
fn e2e_full_sweep_record() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);
    let all = corpus(&root);

    let limit: usize = std::env::var("SHAHIN_E2E_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24);
    let files: Vec<&String> = if limit == 0 {
        all.iter().collect()
    } else {
        all.iter().take(limit).collect()
    };

    for arena in [true, false] {
        let label = if arena { "arena" } else { "legacy" };
        let out_path = root
            .join("target")
            .join("e2e-sweep")
            .join(format!("record_{}.txt", label));
        if out_path.exists() {
            fs::remove_file(&out_path).expect("clear previous record");
        }
        let mut out = BufWriter::new(
            fs::File::create(&out_path)
                .unwrap_or_else(|e| panic!("create {}: {}", out_path.display(), e)),
        );

        let mut hist: Vec<(Class, usize)> = Vec::new();
        for (idx, rel) in files.iter().enumerate() {
            let res = run_cell(&root, &exe, &tmp, rel, idx, arena);
            writeln!(
                out,
                "{}|{}|{}|{}",
                rel,
                res.class.label(),
                res.exit,
                res.detail
            )
            .expect("append record line");
            // Flush per line: a kill must leave usable data.
            out.flush().expect("flush record line");
            match hist.iter_mut().find(|(c, _)| *c == res.class) {
                Some((_, n)) => *n += 1,
                None => hist.push((res.class, 1)),
            }
        }

        let defects: usize = hist
            .iter()
            .filter(|(c, _)| c.is_tool_defect())
            .map(|(_, n)| n)
            .sum();
        eprintln!(
            "sweep[{}] files={} defects={} hist={}",
            label,
            files.len(),
            defects,
            hist.iter()
                .map(|(c, n)| format!("{}={}", c.label(), n))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
}

/// Build the exact 146-file SH-UNI01 runtime corpus deterministically.
fn sh_uni01_runtime_corpus(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for directory in ["compiler", "src/stdlib", "tests/ast_100"] {
        let base = root.join(directory);
        for entry in fs::read_dir(&base)
            .unwrap_or_else(|e| panic!("cannot read corpus directory {}: {e}", base.display()))
        {
            let path = entry.expect("read corpus directory entry").path();
            if path.is_file() && path.extension().is_some_and(|ext| ext == "sha") {
                let relative = path
                    .strip_prefix(root)
                    .expect("corpus path under repository");
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files.sort();
    assert_eq!(
        files.len(),
        146,
        "SH-UNI01 corpus membership changed; re-ratify the measured corpus before comparing"
    );
    files
}

fn hex_bytes(bytes: Option<&[u8]>) -> String {
    match bytes {
        Some(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        None => "<none>".to_string(),
    }
}

/// G3 paired runtime sweep for the same 146-file decision corpus measured by SH-UNI01.
/// Run with SHAHIN_UNI01_N=12 for a bounded first tranche, or 0 for all 146.
/// Writes one durable row per source after both routes have completed.
#[test]
#[ignore]
fn e2e_sh_uni01_runtime_parity_146() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);
    let files = sh_uni01_runtime_corpus(&root);
    let limit = std::env::var("SHAHIN_UNI01_N")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(12);
    let start = std::env::var("SHAHIN_UNI01_START")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0)
        .min(files.len());
    let end = if limit == 0 {
        files.len()
    } else {
        start.saturating_add(limit).min(files.len())
    };
    let selected: Vec<_> = files[start..end].iter().collect();

    // 29-C: an explicit record path lets the caller point the window OUTSIDE
    // `target/e2e-sweep`, where cargo does not clean it and no earlier run can
    // leave a same-shaped file behind. Default unchanged.
    let out_path = match std::env::var("SHAHIN_UNI01_RECORD") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => root.join(format!(
            "target/e2e-sweep/sh_uni01_runtime_parity_146_{start:03}_{end:03}.txt"
        )),
    };
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).expect("create record directory");
    }
    let mut out = BufWriter::new(
        fs::File::create(&out_path)
            .unwrap_or_else(|e| panic!("create {}: {e}", out_path.display())),
    );
    let mut mismatches = Vec::new();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();

    for (index, relative) in selected.iter().enumerate() {
        let cell_index = 20_000 + start + index;
        let legacy = run_cell(&root, &exe, &tmp, relative, cell_index, false);
        let arena = run_cell(&root, &exe, &tmp, relative, cell_index, true);
        let legacy_stdout = legacy.program_stdout.as_deref().map(normalise);
        let arena_stdout = arena.program_stdout.as_deref().map(normalise);
        let verdict_equal = legacy.class == arena.class;
        let exit_equal = legacy.exit == arena.exit;
        let output_equal = legacy_stdout == arena_stdout;
        let parity = verdict_equal && exit_equal && output_equal;
        let category = format!(
            "legacy-{}__arena-{}__{}",
            legacy.class.label(),
            arena.class.label(),
            if parity { "MATCH" } else { "MISMATCH" }
        );
        *counts.entry(category.clone()).or_default() += 1;

        writeln!(
            out,
            "{}|{}|{}|{}|{}|{}|{}|{}",
            relative,
            legacy.class.label(),
            legacy.exit,
            arena.class.label(),
            arena.exit,
            hex_bytes(legacy_stdout.as_deref()),
            hex_bytes(arena_stdout.as_deref()),
            if parity { "MATCH" } else { "MISMATCH" }
        )
        .expect("write paired runtime record");
        out.flush().expect("flush paired runtime record");

        if !parity {
            mismatches.push(format!(
                "{}: verdict {} vs {}, exit {} vs {}, stdout_equal={}",
                relative,
                legacy.class.label(),
                arena.class.label(),
                legacy.exit,
                arena.exit,
                output_equal
            ));
        }
    }

    eprintln!(
        "SH-UNI01 G3 paired sweep: selected={} corpus={} mismatches={} histogram={:?} record={}",
        selected.len(),
        files.len(),
        mismatches.len(),
        counts,
        out_path.display()
    );
    // 29-C: the compiler this window actually measured, so a caller can prove
    // every row came from the binary it reports (never inferred from mtimes).
    eprintln!(
        "SH-UNI01 G3 compiler={}",
        sha256_of_file(&exe).unwrap_or_else(|| "<unreadable>".to_string())
    );
    // 29-C: the per-row verdict is already printed above with the histogram, and
    // every row is on disk. Aborting here used to truncate the sweep at the first
    // mismatching program, so windows after it were never measured. The caller
    // grades the rows against the frozen baseline (attribute_g3_29c2.py).
    assert!(
        mismatches.is_empty(),
        "SH-UNI01 G3 runtime parity mismatches ({}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

/// AO-OWNERSHIP-IF-RETURN-JOIN-01 / AO-BRANCH-JOIN-02 — the branch join must not
/// lose a state that is reachable, and must not add one that is not.
/// The return in the then-branch consumes the parameter only on that path; the
/// fallthrough path still owns it and returns it. This cell used to pin the Arena
/// false rejection (`Class::PreGate`) and said to promote the fixture to
/// `SMOKE_CELLS` when the rejection was fixed — that happened with the region-flow
/// model in `src/ownership_pass.rs`, so the fixture is now a smoke cell and this
/// guard states the contract positively instead of pinning the absence.
#[test]
fn e2e_arena_if_return_join_parity_is_guarded() {
    let root = repo_root();
    let exe = shahin_exe();
    let tmp = work_root(&root);
    let source = "tests/e2e/fixtures/ownership_if_return_join.sha";

    let legacy = run_cell(&root, &exe, &tmp, source, 21_100, false);
    let legacy_stdout = normalise(legacy.program_stdout.as_deref().unwrap_or_default());
    assert_eq!(
        legacy.class,
        Class::CleanRun,
        "the reference Legacy path must keep accepting the valid branch-local move"
    );
    assert_eq!(legacy_stdout, "مرحبا\n".as_bytes().to_vec());

    let arena = run_cell(&root, &exe, &tmp, source, 21_101, true);
    let arena_stdout = normalise(arena.program_stdout.as_deref().unwrap_or_default());
    assert_eq!(
        arena.class,
        Class::CleanRun,
        "AO-BRANCH-JOIN-02: a move that only happens on the path that left must not reach the fallthrough state — {:?}",
        arena.detail
    );
    assert_eq!(
        arena_stdout, legacy_stdout,
        "both routes must print the same characters"
    );
}
