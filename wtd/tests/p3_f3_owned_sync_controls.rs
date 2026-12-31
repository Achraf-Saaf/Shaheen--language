//! P3/F3 — ownership-based data-race-free synchronization: an ownership-guarded
//! mutable cell whose value is reachable only through an exclusive owned guard
//! token (`خلية_ملكية_*` nine-builtin surface).
//!
//! Frozen preregistration: docs/compiler/AO-P3-F3-OWNED-SYNC-PREREG-01.md.
//!
//! Every control runs its program on both routes (Legacy default and Arena
//! `--arena`) using the production `shahin` binary built for the current Cargo
//! profile; run the target in debug and in release to cover both profiles.
//! Output executables and IR are generated inside unique temporary directories;
//! nothing is added to the repository.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

mod common;

use common::timeouts;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn set_toolchain_env(cmd: &mut Command) {
    cmd.env("SHAHIN_LLVM_PREFIX", common::toolchain::llvm_prefix());
    cmd.env("SHAHIN_W64DEVKIT", common::toolchain::w64devkit());
}

struct RunResult {
    success: bool,
    code: Option<i32>,
    timed_out: bool,
    stdout: String,
    stderr: String,
}

impl RunResult {
    fn combined(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

fn run_with_timeout(cmd: &mut Command, timeout: Duration) -> RunResult {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    // POSIX: put the child in its own process group so a timeout can kill the
    // whole tree (compiler plus any gcc/llc/compiled program children).
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RunResult {
                success: false,
                code: None,
                timed_out: false,
                stdout: String::new(),
                stderr: format!("spawn failed: {e}"),
            }
        }
    };
    let mut child_stdout = child.stdout.take().expect("stdout piped");
    let mut child_stderr = child.stderr.take().expect("stderr piped");
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = child_stdout.read_to_end(&mut buf);
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = child_stderr.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() > timeout {
                    timed_out = true;
                    // Kill the whole tree so no orphaned compiler or compiled
                    // program child keeps running after the timeout.
                    #[cfg(windows)]
                    {
                        let _ = Command::new("taskkill")
                            .args(["/PID", &child.id().to_string(), "/T", "/F"])
                            .output();
                    }
                    #[cfg(unix)]
                    {
                        extern "C" {
                            fn kill(pid: i32, sig: i32) -> i32;
                        }
                        // Negative pid = the process group created at spawn.
                        unsafe {
                            kill(-(child.id() as i32), 9);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out_buf = out_thread.join().unwrap_or_default();
    let err_buf = err_thread.join().unwrap_or_default();
    RunResult {
        success: status.map(|s| s.success()).unwrap_or(false),
        code: status.and_then(|s| s.code()),
        timed_out,
        stdout: String::from_utf8_lossy(&out_buf).to_string(),
        stderr: String::from_utf8_lossy(&err_buf).to_string(),
    }
}

struct CaseResult {
    compile: RunResult,
    exe_exists: bool,
    ir_exists: bool,
    ir: String,
    run: Option<RunResult>,
}

fn compile_in(
    dir: &Path,
    arena: bool,
    source: &str,
    extra_args: &[&str],
    timeout: Duration,
) -> CaseResult {
    let source_path = dir.join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(shahin_bin());
    cmd.arg(&source_path).current_dir(dir);
    if arena {
        cmd.arg("--arena");
    }
    for arg in extra_args {
        cmd.arg(arg);
    }
    set_toolchain_env(&mut cmd);
    let compile = run_with_timeout(&mut cmd, timeout);
    let exe_path = dir.join("output.exe");
    let exe_exists = exe_path.is_file();
    let ir_path = dir.join("output.exe.ll");
    let ir_exists = ir_path.is_file();
    let ir = fs::read_to_string(&ir_path).unwrap_or_default();
    CaseResult {
        compile,
        exe_exists,
        ir_exists,
        ir,
        run: None,
    }
}

fn compile_and_run(arena: bool, source: &str, timeout: Duration) -> CaseResult {
    let dir = tempfile::tempdir().expect("workspace");
    let mut case = compile_in(dir.path(), arena, source, &[], timeout);
    if case.exe_exists {
        let mut cmd = Command::new(dir.path().join("output.exe"));
        cmd.current_dir(dir.path());
        let run = run_with_timeout(&mut cmd, timeout);
        case.run = Some(run);
    }
    case
}

fn assert_compile_and_run_ok(label: &str, arena: bool, case: &CaseResult) {
    assert!(
        !case.compile.timed_out,
        "{label} (arena={arena}): compiler timed out\n{}",
        case.compile.combined()
    );
    assert_eq!(
        case.compile.code,
        Some(0),
        "{label} (arena={arena}): compiler/CLI run failed\n{}",
        case.compile.combined()
    );
    assert!(
        case.exe_exists,
        "{label} (arena={arena}): output.exe was not produced\n{}",
        case.compile.combined()
    );
    let run = case
        .run
        .as_ref()
        .unwrap_or_else(|| panic!("{label} (arena={arena}): executable was not run"));
    assert!(
        !run.timed_out,
        "{label} (arena={arena}): executable timed out\nstdout:\n{}\nstderr:\n{}",
        run.stdout,
        run.stderr
    );
    assert_eq!(
        run.code,
        Some(0),
        "{label} (arena={arena}): executable exited non-zero\nstdout:\n{}\nstderr:\n{}",
        run.stdout,
        run.stderr
    );
}

fn assert_rejected(label: &str, arena: bool, source: &str) {
    let dir = tempfile::tempdir().expect("workspace");
    let case = compile_in(dir.path(), arena, source, &[], timeouts::compile_timeout());
    assert!(
        !case.compile.timed_out,
        "{label} (arena={arena}): negative compile timed out"
    );
    assert_ne!(
        case.compile.code,
        Some(0),
        "{label} (arena={arena}): program was accepted instead of rejected fail-closed\n{}",
        case.compile.combined()
    );
    assert!(
        !case.exe_exists,
        "{label} (arena={arena}): output.exe must not be produced for a rejected program"
    );
}

fn clean_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn expected(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|s| s.to_string()).collect()
}

fn tail_after<'a>(lines: &'a [String], marker: &str, label: &str, arena: bool) -> &'a [String] {
    let pos = lines
        .iter()
        .position(|l| l == marker)
        .unwrap_or_else(|| {
            panic!(
                "{label} (arena={arena}): marker `{marker}` missing\nlines: {lines:?}"
            )
        });
    &lines[pos..]
}

// ─── Control 1 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_lifecycle_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(10)
    إذا (خ > 0) { اطبع_نص("NEW_POS") }
    متغير ح: عدد = خلية_ملكية_اقفل(خ)
    إذا (ح > 0) { اطبع_نص("LOCK_POS") }
    اطبع_نص("READ0")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("ADD")
    اطبع_عدد(خلية_ملكية_أضف(ح, 5))
    اطبع_نص("READ1")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("WRITE")
    اطبع_عدد(خلية_ملكية_اكتب(ح, 42))
    اطبع_نص("READ2")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("REL_LOCKED")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    اطبع_نص("UNLOCK1")
    اطبع_عدد(خلية_ملكية_افتح(ح))
    اطبع_نص("UNLOCK2")
    اطبع_عدد(خلية_ملكية_افتح(ح))
    اطبع_نص("STALE_WRITE")
    اطبع_عدد(خلية_ملكية_اكتب(ح, 99))
    اطبع_نص("STALE_READ")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("STALE_ADD")
    اطبع_عدد(خلية_ملكية_أضف(ح, 1))
    اطبع_نص("RELEASE1")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    اطبع_نص("RELEASE2")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    اطبع_نص("STALE_LOCK")
    اطبع_عدد(خلية_ملكية_اقفل(خ))
    اطبع_نص("VALID")
    اطبع_عدد(خلية_ملكية_صالحة(خ))
    رجع 0
}
"#;
    let expected_lines = expected(&[
        "NEW_POS",
        "LOCK_POS",
        "READ0",
        "10",
        "ADD",
        "1",
        "READ1",
        "15",
        "WRITE",
        "1",
        "READ2",
        "42",
        "REL_LOCKED",
        "0",
        "UNLOCK1",
        "1",
        "UNLOCK2",
        "0",
        "STALE_WRITE",
        "0",
        "STALE_READ",
        "0",
        "STALE_ADD",
        "0",
        "RELEASE1",
        "1",
        "RELEASE2",
        "0",
        "STALE_LOCK",
        "0",
        "VALID",
        "0",
    ]);
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 1", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines, expected_lines,
            "control 1 (arena={arena}): owned-cell lifecycle wrong\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 2 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_invalid_tokens_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ت0: عدد = 0
    متغير ت1: عدد = -1
    متغير ت2: عدد = 1
    متغير ت3: عدد = 1024
    متغير ت4: عدد = 12345
    متغير ت5: عدد = 65536
    متغير ت6: عدد = -999999

    اطبع_عدد(خلية_ملكية_اقفل(ت0))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت0))
    اطبع_عدد(خلية_ملكية_اقرأ(ت0))
    اطبع_عدد(خلية_ملكية_اكتب(ت0, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت0, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت0))
    اطبع_عدد(خلية_ملكية_حرر(ت0))
    اطبع_عدد(خلية_ملكية_صالحة(ت0))

    اطبع_عدد(خلية_ملكية_اقفل(ت1))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت1))
    اطبع_عدد(خلية_ملكية_اقرأ(ت1))
    اطبع_عدد(خلية_ملكية_اكتب(ت1, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت1, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت1))
    اطبع_عدد(خلية_ملكية_حرر(ت1))
    اطبع_عدد(خلية_ملكية_صالحة(ت1))

    اطبع_عدد(خلية_ملكية_اقفل(ت2))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت2))
    اطبع_عدد(خلية_ملكية_اقرأ(ت2))
    اطبع_عدد(خلية_ملكية_اكتب(ت2, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت2, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت2))
    اطبع_عدد(خلية_ملكية_حرر(ت2))
    اطبع_عدد(خلية_ملكية_صالحة(ت2))

    اطبع_عدد(خلية_ملكية_اقفل(ت3))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت3))
    اطبع_عدد(خلية_ملكية_اقرأ(ت3))
    اطبع_عدد(خلية_ملكية_اكتب(ت3, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت3, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت3))
    اطبع_عدد(خلية_ملكية_حرر(ت3))
    اطبع_عدد(خلية_ملكية_صالحة(ت3))

    اطبع_عدد(خلية_ملكية_اقفل(ت4))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت4))
    اطبع_عدد(خلية_ملكية_اقرأ(ت4))
    اطبع_عدد(خلية_ملكية_اكتب(ت4, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت4, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت4))
    اطبع_عدد(خلية_ملكية_حرر(ت4))
    اطبع_عدد(خلية_ملكية_صالحة(ت4))

    اطبع_عدد(خلية_ملكية_اقفل(ت5))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت5))
    اطبع_عدد(خلية_ملكية_اقرأ(ت5))
    اطبع_عدد(خلية_ملكية_اكتب(ت5, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت5, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت5))
    اطبع_عدد(خلية_ملكية_حرر(ت5))
    اطبع_عدد(خلية_ملكية_صالحة(ت5))

    اطبع_عدد(خلية_ملكية_اقفل(ت6))
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(ت6))
    اطبع_عدد(خلية_ملكية_اقرأ(ت6))
    اطبع_عدد(خلية_ملكية_اكتب(ت6, 7))
    اطبع_عدد(خلية_ملكية_أضف(ت6, 7))
    اطبع_عدد(خلية_ملكية_افتح(ت6))
    اطبع_عدد(خلية_ملكية_حرر(ت6))
    اطبع_عدد(خلية_ملكية_صالحة(ت6))
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 2", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines,
            expected(&vec!["0"; 56]),
            "control 2 (arena={arena}): invalid tokens must all fail closed with 0\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 3 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_stale_guard_race_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(7)
    متغير ح: عدد = خلية_ملكية_اقفل(خ)
    متغير فتح_أول: عدد = خلية_ملكية_افتح(ح)
    اطبع_نص("FIRST")
    اطبع_عدد(فتح_أول)

    متغير خ0: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ1: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ2: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ3: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ4: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ5: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ6: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)
    متغير خ7: عدد = خيط_شغّل(|حارس_قديم: عدد| {
        اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 999) * 10 + 1)
        اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم) * 10 + 2)
    }, ح)

    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)

    متغير ح2: عدد = خلية_ملكية_اقفل(خ)
    اطبع_نص("REACQUIRED")
    إذا (ح2 > 0) { اطبع_نص("LOCK_POS") }
    اطبع_نص("VALUE")
    اطبع_عدد(خلية_ملكية_اقرأ(ح2))
    اطبع_نص("UNLOCK")
    اطبع_عدد(خلية_ملكية_افتح(ح2))
    اطبع_نص("JOINS")
    اطبع_عدد(ن0)
    اطبع_عدد(ن1)
    اطبع_عدد(ن2)
    اطبع_عدد(ن3)
    اطبع_عدد(ن4)
    اطبع_عدد(ن5)
    اطبع_عدد(ن6)
    اطبع_عدد(ن7)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 3", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert!(
            lines.len() >= 2 + 16,
            "control 3 (arena={arena}): expected FIRST pair + 16 worker lines\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            lines[0..2],
            ["FIRST".to_string(), "1".to_string()],
            "control 3 (arena={arena}): first unlock must return 1\nstdout:\n{}",
            run.stdout
        );
        let mut writes_ok = 0;
        let mut reads_ok = 0;
        for line in &lines[2..18] {
            match line.as_str() {
                "1" => writes_ok += 1,
                "2" => reads_ok += 1,
                other => panic!(
                    "control 3 (arena={arena}): stale guard operation succeeded or returned unexpected `{other}`\nstdout:\n{}",
                    run.stdout
                ),
            }
        }
        assert_eq!(
            (writes_ok, reads_ok),
            (8, 8),
            "control 3 (arena={arena}): all 8 stale writes and 8 stale reads must fail closed\nstdout:\n{}",
            run.stdout
        );
        let tail = tail_after(&lines, "REACQUIRED", "control 3", arena);
        let expected_tail = expected(&[
            "REACQUIRED",
            "LOCK_POS",
            "VALUE",
            "7",
            "UNLOCK",
            "1",
            "JOINS",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
        ]);
        assert_eq!(
            tail, expected_tail,
            "control 3 (arena={arena}): stale writes changed the value or join failed\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 4 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_guard_exclusivity_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(55)

    متغير خ0: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ1: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ2: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ3: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ4: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ5: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ6: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)
    متغير خ7: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل_محاولة(خلية)
        اطبع_عدد(ح * 10 + 1)
        وقت_نوم(800)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 2)
    }, خ)

    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)

    اطبع_نص("JOINS")
    اطبع_عدد(ن0)
    اطبع_عدد(ن1)
    اطبع_عدد(ن2)
    اطبع_عدد(ن3)
    اطبع_عدد(ن4)
    اطبع_عدد(ن5)
    اطبع_عدد(ن6)
    اطبع_عدد(ن7)

    متغير ق: عدد = خلية_ملكية_اقفل_محاولة(خ)
    إذا (ق > 0) { اطبع_نص("MAIN_LOCK_POS") }
    متغير ح2: عدد = خلية_ملكية_اقفل_محاولة(خ)
    اطبع_نص("DOUBLE_TRY")
    اطبع_عدد(ح2)
    اطبع_نص("MAIN_READ")
    اطبع_عدد(خلية_ملكية_اقرأ(ق))
    اطبع_نص("MAIN_OPEN")
    اطبع_عدد(خلية_ملكية_افتح(ق))
    اطبع_نص("MAIN_AFTER")
    اطبع_عدد(خلية_ملكية_صالحة(خ))
    اطبع_نص("RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 4", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        let join_pos = lines
            .iter()
            .position(|l| l == "JOINS")
            .unwrap_or_else(|| {
                panic!(
                    "control 4 (arena={arena}): JOINS missing\nstdout:\n{}",
                    run.stdout
                )
            });
        let worker_lines = &lines[..join_pos];
        assert_eq!(
            worker_lines.len(),
            16,
            "control 4 (arena={arena}): expected 16 worker lines (2 per worker)\nstdout:\n{}",
            run.stdout
        );
        let mut try_zero = 0;
        let mut try_positive = 0;
        let mut open_ok = 0;
        let mut open_zero = 0;
        for line in worker_lines {
            let v: i64 = line.parse().unwrap_or_else(|_| {
                panic!(
                    "control 4 (arena={arena}): non-numeric worker line `{line}`\nstdout:\n{}",
                    run.stdout
                )
            });
            match v % 10 {
                1 => {
                    if v == 1 {
                        try_zero += 1;
                    } else if v > 1 {
                        try_positive += 1;
                    } else {
                        panic!(
                            "control 4 (arena={arena}): malformed try line `{line}`\nstdout:\n{}",
                            run.stdout
                        );
                    }
                }
                2 => {
                    if v == 12 {
                        open_ok += 1;
                    } else if v == 2 {
                        open_zero += 1;
                    } else {
                        panic!(
                            "control 4 (arena={arena}): open must return 1 for winner and 0 for losers, got `{line}`\nstdout:\n{}",
                            run.stdout
                        );
                    }
                }
                _ => panic!(
                    "control 4 (arena={arena}): unexpected encoded worker line `{line}`\nstdout:\n{}",
                    run.stdout
                ),
            }
        }
        assert_eq!(
            (try_zero, try_positive, open_ok, open_zero),
            (7, 1, 1, 7),
            "control 4 (arena={arena}): non-blocking guard acquisition must be exclusive\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            &lines[join_pos..],
            expected(&[
                "JOINS",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "MAIN_LOCK_POS",
                "DOUBLE_TRY",
                "0",
                "MAIN_READ",
                "55",
                "MAIN_OPEN",
                "1",
                "MAIN_AFTER",
                "1",
                "RELEASE",
                "1",
            ]),
            "control 4 (arena={arena}): cell must be usable after winner opens its guard\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 5 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_positive_guarded_add_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(0)

    متغير خ0: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ1: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ2: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ3: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ4: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ5: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ6: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)
    متغير خ7: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        اطبع_عدد(خلية_ملكية_أضف(ح, 25000) * 10 + 2)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 3)
    }, خ)

    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)

    اطبع_نص("JOINS")
    اطبع_عدد(ن0)
    اطبع_عدد(ن1)
    اطبع_عدد(ن2)
    اطبع_عدد(ن3)
    اطبع_عدد(ن4)
    اطبع_عدد(ن5)
    اطبع_عدد(ن6)
    اطبع_عدد(ن7)

    متغير ح: عدد = خلية_ملكية_اقفل(خ)
    إذا (ح > 0) { اطبع_نص("FINAL_LOCK_POS") }
    اطبع_نص("FINAL_VALUE")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("FINAL_OPEN")
    اطبع_عدد(خلية_ملكية_افتح(ح))
    اطبع_نص("FINAL_RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    اطبع_نص("FINAL_VALID")
    اطبع_عدد(خلية_ملكية_صالحة(خ))
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 5", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        let join_pos = tail_after(&lines, "JOINS", "control 5", arena);
        let join_start = lines.len() - join_pos.len();
        let worker_lines = &lines[..join_start];
        assert_eq!(
            worker_lines.len(),
            24,
            "control 5 (arena={arena}): expected 24 worker lines (3 per worker)\nstdout:\n{}",
            run.stdout
        );
        let mut lock_pos = 0;
        let mut add_ok = 0;
        let mut open_ok = 0;
        for line in worker_lines {
            let v: i64 = line.parse().unwrap_or_else(|_| {
                panic!(
                    "control 5 (arena={arena}): non-numeric worker line `{line}`\nstdout:\n{}",
                    run.stdout
                )
            });
            match v % 10 {
                1 if v > 1 => lock_pos += 1,
                2 if v == 12 => add_ok += 1,
                3 if v == 13 => open_ok += 1,
                _ => panic!(
                    "control 5 (arena={arena}): guarded add/open failed, encoded `{line}`\nstdout:\n{}",
                    run.stdout
                ),
            }
        }
        assert_eq!(
            (lock_pos, add_ok, open_ok),
            (8, 8, 8),
            "control 5 (arena={arena}): every worker must lock, add under guard, and open\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            join_pos,
            expected(&[
                "JOINS",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "FINAL_LOCK_POS",
                "FINAL_VALUE",
                "200000",
                "FINAL_OPEN",
                "1",
                "FINAL_RELEASE",
                "1",
                "FINAL_VALID",
                "0",
            ]),
            "control 5 (arena={arena}): final value must be exactly 200000\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 6 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_positive_guarded_read_write_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(0)

    متغير خ0: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ1: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ2: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ3: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ4: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ5: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ6: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)
    متغير خ7: عدد = خيط_شغّل(|خلية: عدد| {
        متغير ح: عدد = خلية_ملكية_اقفل(خلية)
        اطبع_عدد(ح * 10 + 1)
        متغير ق: عدد = خلية_ملكية_اقرأ(ح)
        اطبع_عدد(ق * 10 + 2)
        اطبع_عدد(خلية_ملكية_اكتب(ح, ق + 25000) * 10 + 3)
        اطبع_عدد(خلية_ملكية_افتح(ح) * 10 + 4)
    }, خ)

    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)

    اطبع_نص("JOINS")
    اطبع_عدد(ن0)
    اطبع_عدد(ن1)
    اطبع_عدد(ن2)
    اطبع_عدد(ن3)
    اطبع_عدد(ن4)
    اطبع_عدد(ن5)
    اطبع_عدد(ن6)
    اطبع_عدد(ن7)

    متغير ح: عدد = خلية_ملكية_اقفل(خ)
    إذا (ح > 0) { اطبع_نص("FINAL_LOCK_POS") }
    اطبع_نص("FINAL_VALUE")
    اطبع_عدد(خلية_ملكية_اقرأ(ح))
    اطبع_نص("FINAL_OPEN")
    اطبع_عدد(خلية_ملكية_افتح(ح))
    اطبع_نص("FINAL_RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 6", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        let join_pos = tail_after(&lines, "JOINS", "control 6", arena);
        let join_start = lines.len() - join_pos.len();
        let worker_lines = &lines[..join_start];
        assert_eq!(
            worker_lines.len(),
            32,
            "control 6 (arena={arena}): expected 32 worker lines (4 per worker)\nstdout:\n{}",
            run.stdout
        );
        let mut lock_pos = 0;
        let mut reads: Vec<i64> = Vec::new();
        let mut writes = 0;
        let mut opens = 0;
        for line in worker_lines {
            let v: i64 = line.parse().unwrap_or_else(|_| {
                panic!(
                    "control 6 (arena={arena}): non-numeric worker line `{line}`\nstdout:\n{}",
                    run.stdout
                )
            });
            match v % 10 {
                1 if v > 1 => lock_pos += 1,
                2 => reads.push((v - 2) / 10),
                3 if v == 13 => writes += 1,
                4 if v == 14 => opens += 1,
                _ => panic!(
                    "control 6 (arena={arena}): read/write/open failed under guard, encoded `{line}`\nstdout:\n{}",
                    run.stdout
                ),
            }
        }
        reads.sort();
        assert_eq!(
            reads,
            vec![0, 25000, 50000, 75000, 100000, 125000, 150000, 175000],
            "control 6 (arena={arena}): guarded read-modify-write did not serialize\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            (lock_pos, writes, opens),
            (8, 8, 8),
            "control 6 (arena={arena}): every worker must lock, write under guard, and open\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            join_pos,
            expected(&[
                "JOINS",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "FINAL_LOCK_POS",
                "FINAL_VALUE",
                "200000",
                "FINAL_OPEN",
                "1",
                "FINAL_RELEASE",
                "1",
            ]),
            "control 6 (arena={arena}): final value must be exactly 200000\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 7 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_release_race_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(9)

    متغير خ0: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ1: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ2: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ3: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ4: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ5: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ6: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)
    متغير خ7: عدد = خيط_شغّل(|خلية: عدد| {
        اطبع_عدد(خلية_ملكية_حرر(خلية))
    }, خ)

    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)

    اطبع_نص("JOINS")
    اطبع_عدد(ن0)
    اطبع_عدد(ن1)
    اطبع_عدد(ن2)
    اطبع_عدد(ن3)
    اطبع_عدد(ن4)
    اطبع_عدد(ن5)
    اطبع_عدد(ن6)
    اطبع_عدد(ن7)
    اطبع_نص("VALID")
    اطبع_عدد(خلية_ملكية_صالحة(خ))
    اطبع_نص("LOCK")
    اطبع_عدد(خلية_ملكية_اقفل(خ))
    اطبع_نص("TRY")
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(خ))
    اطبع_نص("RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(خ))
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 7", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        let join_pos = lines
            .iter()
            .position(|l| l == "JOINS")
            .unwrap_or_else(|| {
                panic!(
                    "control 7 (arena={arena}): JOINS missing\nstdout:\n{}",
                    run.stdout
                )
            });
        let worker_lines = &lines[..join_pos];
        assert_eq!(
            worker_lines.len(),
            8,
            "control 7 (arena={arena}): expected 8 release results\nstdout:\n{}",
            run.stdout
        );
        let ones = worker_lines.iter().filter(|l| l.as_str() == "1").count();
        let zeros = worker_lines.iter().filter(|l| l.as_str() == "0").count();
        assert_eq!(
            (ones, zeros),
            (1, 7),
            "control 7 (arena={arena}): exactly one concurrent release must succeed\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            &lines[join_pos..],
            expected(&[
                "JOINS",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "0",
                "VALID",
                "0",
                "LOCK",
                "0",
                "TRY",
                "0",
                "RELEASE",
                "0",
            ]),
            "control 7 (arena={arena}): released cell must fail closed afterwards\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 8 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_generation_reuse_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير قديم: عدد = 0
    متغير حارس_قديم: عدد = 0
    متغير فشل: عدد = 0
    متغير i: عدد = 0
    بينما (i < 200) {
        متغير خ: عدد = خلية_ملكية_جديدة(i)
        إذا (خ <= 0) { فشل = فشل + 1 }
        إذا (i == 0) { قديم = خ }
        متغير ح: عدد = خلية_ملكية_اقفل(خ)
        إذا (i == 0) { حارس_قديم = ح }
        متغير ف: عدد = خلية_ملكية_افتح(ح)
        متغير ر: عدد = خلية_ملكية_حرر(خ)
        إذا (ف != 1) { فشل = فشل + 1 }
        إذا (ر != 1) { فشل = فشل + 1 }
        i = i + 1
    }
    متغير جديد: عدد = خلية_ملكية_جديدة(777)
    اطبع_نص("FAILS")
    اطبع_عدد(فشل)
    اطبع_نص("DIFFERENT")
    إذا (جديد != قديم) {
        اطبع_نص("YES")
    } وإلا {
        اطبع_نص("NO")
    }
    اطبع_نص("OLD_VALID")
    اطبع_عدد(خلية_ملكية_صالحة(قديم))
    اطبع_نص("OLD_LOCK")
    اطبع_عدد(خلية_ملكية_اقفل(قديم))
    اطبع_نص("OLD_TRY")
    اطبع_عدد(خلية_ملكية_اقفل_محاولة(قديم))
    اطبع_نص("OLD_READ_G")
    اطبع_عدد(خلية_ملكية_اقرأ(حارس_قديم))
    اطبع_نص("OLD_WRITE_G")
    اطبع_عدد(خلية_ملكية_اكتب(حارس_قديم, 9))
    اطبع_نص("OLD_ADD_G")
    اطبع_عدد(خلية_ملكية_أضف(حارس_قديم, 1))
    اطبع_نص("OLD_OPEN_G")
    اطبع_عدد(خلية_ملكية_افتح(حارس_قديم))
    اطبع_نص("OLD_RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(قديم))
    اطبع_نص("NEW_VALID")
    اطبع_عدد(خلية_ملكية_صالحة(جديد))
    متغير حج: عدد = خلية_ملكية_اقفل(جديد)
    اطبع_نص("NEW_READ")
    اطبع_عدد(خلية_ملكية_اقرأ(حج))
    اطبع_نص("NEW_OPEN")
    اطبع_عدد(خلية_ملكية_افتح(حج))
    اطبع_نص("NEW_RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(جديد))
    رجع 0
}
"#;
    let expected_lines = expected(&[
        "FAILS",
        "0",
        "DIFFERENT",
        "YES",
        "OLD_VALID",
        "0",
        "OLD_LOCK",
        "0",
        "OLD_TRY",
        "0",
        "OLD_READ_G",
        "0",
        "OLD_WRITE_G",
        "0",
        "OLD_ADD_G",
        "0",
        "OLD_OPEN_G",
        "0",
        "OLD_RELEASE",
        "0",
        "NEW_VALID",
        "1",
        "NEW_READ",
        "777",
        "NEW_OPEN",
        "1",
        "NEW_RELEASE",
        "1",
    ]);
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 8", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines, expected_lines,
            "control 8 (arena={arena}): slot reuse must invalidate old tokens\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 9 ───────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_table_exhaustion_bounded_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير عدد_الخلايا: عدد = 0
    متغير أول: عدد = 0
    متغير i: عدد = 0
    بينما (i < 1030) {
        متغير خ: عدد = خلية_ملكية_جديدة(i)
        إذا (خ > 0) {
            عدد_الخلايا = عدد_الخلايا + 1
            إذا (خلية_ملكية_صالحة(خ) != 1) {
                اطبع_نص("BAD_VALID")
            }
            إذا (i == 0) { أول = خ }
        }
        i = i + 1
    }
    اطبع_نص("COUNT")
    اطبع_عدد(عدد_الخلايا)
    اطبع_نص("NEXT")
    اطبع_عدد(خلية_ملكية_جديدة(9999))
    اطبع_نص("RELEASE_ONE")
    اطبع_عدد(خلية_ملكية_حرر(أول))
    متغير جديد: عدد = خلية_ملكية_جديدة(7)
    اطبع_نص("REUSED_POS")
    إذا (جديد > 0) {
        اطبع_نص("YES")
    } وإلا {
        اطبع_نص("NO")
    }
    اطبع_نص("REUSED_DIFFERENT")
    إذا (جديد != أول) { اطبع_نص("YES") } وإلا { اطبع_نص("NO") }
    اطبع_نص("OLD_VALID")
    اطبع_عدد(خلية_ملكية_صالحة(أول))
    اطبع_نص("NEW_VALID")
    اطبع_عدد(خلية_ملكية_صالحة(جديد))
    اطبع_نص("FULL_AGAIN")
    اطبع_عدد(خلية_ملكية_جديدة(8))
    رجع 0
}
"#;
    let expected_lines = expected(&[
        "COUNT",
        "1024",
        "NEXT",
        "0",
        "RELEASE_ONE",
        "1",
        "REUSED_POS",
        "YES",
        "REUSED_DIFFERENT",
        "YES",
        "OLD_VALID",
        "0",
        "NEW_VALID",
        "1",
        "FULL_AGAIN",
        "0",
    ]);
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 9", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines, expected_lines,
            "control 9 (arena={arena}): bounded 1024-cell table exhaustion wrong\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 10 ──────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_ir_and_runtime_contract_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خلية_ملكية_جديدة(5)
    متغير ح: عدد = خلية_ملكية_اقفل(خ)
    متغير ب: عدد = خلية_ملكية_اقفل_محاولة(خ)
    متغير ق: عدد = خلية_ملكية_اقرأ(ح)
    متغير ك: عدد = خلية_ملكية_اكتب(ح, ق)
    متغير ض: عدد = خلية_ملكية_أضف(ح, 1)
    متغير ف: عدد = خلية_ملكية_افتح(ح)
    متغير ر: عدد = خلية_ملكية_حرر(خ)
    متغير ص: عدد = خلية_ملكية_صالحة(خ)
    رجع 0
}
"#;
    let decls = [
        "declare i64 @shahin_owned_cell_new(i64)",
        "declare i64 @shahin_owned_cell_lock(i64)",
        "declare i64 @shahin_owned_cell_try_lock(i64)",
        "declare i64 @shahin_owned_cell_read(i64)",
        "declare i64 @shahin_owned_cell_write(i64, i64)",
        "declare i64 @shahin_owned_cell_add(i64, i64)",
        "declare i64 @shahin_owned_cell_unlock(i64)",
        "declare i64 @shahin_owned_cell_release(i64)",
        "declare i64 @shahin_owned_cell_valid(i64)",
    ];
    let symbols = [
        "shahin_owned_cell_new",
        "shahin_owned_cell_lock",
        "shahin_owned_cell_try_lock",
        "shahin_owned_cell_read",
        "shahin_owned_cell_write",
        "shahin_owned_cell_add",
        "shahin_owned_cell_unlock",
        "shahin_owned_cell_release",
        "shahin_owned_cell_valid",
    ];
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let case = compile_in(dir.path(), arena, src, &[], timeouts::compile_timeout());
        assert!(
            !case.compile.timed_out,
            "control 10 (arena={arena}): compiler timed out\n{}",
            case.compile.combined()
        );
        assert_eq!(
            case.compile.code,
            Some(0),
            "control 10 (arena={arena}): compiler failed\n{}",
            case.compile.combined()
        );
        assert!(
            case.exe_exists,
            "control 10 (arena={arena}): output.exe was not produced\n{}",
            case.compile.combined()
        );
        assert!(
            case.ir_exists && !case.ir.is_empty(),
            "control 10 (arena={arena}): IR was not produced"
        );
        for decl in decls {
            assert!(
                case.ir.lines().any(|l| l.trim() == decl),
                "control 10 (arena={arena}): missing exact `{decl}` in IR:\n{}",
                case.ir
            );
        }
        for sym in symbols {
            let calls: Vec<&str> = case
                .ir
                .lines()
                .filter(|l| l.contains(&format!("call i64 @{sym}(")))
                .collect();
            assert!(
                !calls.is_empty(),
                "control 10 (arena={arena}): no call site for `{sym}` in IR:\n{}",
                case.ir
            );
            for call in calls {
                assert!(
                    !call.contains("i8*") && !call.contains("@.str") && !call.contains("getelementptr"),
                    "control 10 (arena={arena}): `{sym}` call must use numeric i64 operands only, got `{call}`"
                );
                assert!(
                    call.contains("(i64") || call.contains("(i64, i64"),
                    "control 10 (arena={arena}): `{sym}` call lacks i64 operand signature: `{call}`"
                );
            }
        }
    }
}

// ─── Control 11 ──────────────────────────────────────────────────────────
#[test]
fn p3_f3_owned_cell_invalid_call_shapes_both_routes() {
    let cases: [(&str, &str); 23] = [
        ("new-0", "خلية_ملكية_جديدة()"),
        ("new-2", "خلية_ملكية_جديدة(1, 2)"),
        ("lock-0", "خلية_ملكية_اقفل()"),
        ("try-2", "خلية_ملكية_اقفل_محاولة(1, 2)"),
        ("read-0", "خلية_ملكية_اقرأ()"),
        ("write-1", "خلية_ملكية_اكتب(1)"),
        ("write-3", "خلية_ملكية_اكتب(1, 2, 3)"),
        ("add-1", "خلية_ملكية_أضف(1)"),
        ("add-3", "خلية_ملكية_أضف(1, 2, 3)"),
        ("unlock-0", "خلية_ملكية_افتح()"),
        ("release-0", "خلية_ملكية_حرر()"),
        ("valid-0", "خلية_ملكية_صالحة()"),
        ("new-str", "خلية_ملكية_جديدة(\"نص\")"),
        ("lock-str", "خلية_ملكية_اقفل(\"نص\")"),
        ("try-str", "خلية_ملكية_اقفل_محاولة(\"نص\")"),
        ("read-str", "خلية_ملكية_اقرأ(\"نص\")"),
        ("write-str2", "خلية_ملكية_اكتب(1, \"نص\")"),
        ("write-str1", "خلية_ملكية_اكتب(\"نص\", 1)"),
        ("add-str2", "خلية_ملكية_أضف(1, \"نص\")"),
        ("add-str1", "خلية_ملكية_أضف(\"نص\", 1)"),
        ("unlock-str", "خلية_ملكية_افتح(\"نص\")"),
        ("release-str", "خلية_ملكية_حرر(\"نص\")"),
        ("valid-str", "خلية_ملكية_صالحة(\"نص\")"),
    ];
    for (name, call) in cases {
        let src = format!(
            "دالة رئيسية() -> عدد {{\n    متغير نتيجة: عدد = {call}\n    رجع 0\n}}\n"
        );
        for arena in [false, true] {
            assert_rejected(&format!("control 11 {name}"), arena, &src);
        }
    }
}

// ─── Control 12 ──────────────────────────────────────────────────────────
#[test]
fn p3_f3_existing_sync_net_thread_surface_unaffected_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خادم: عدد = شبكة_استمع(0)
    متغير منفذ: عدد = شبكة_منفذ(خادم)
    إذا (منفذ > 0) { اطبع_نص("LISTEN_OK") }
    متغير عميل: عدد = شبكة_وصل("127.0.0.1", منفذ)
    متغير مقبول: عدد = شبكة_اقبل(خادم)
    متغير مرسل: عدد = شبكة_أرسل(عميل, "abc")
    اطبع_نص("SENT")
    اطبع_عدد(مرسل)
    متغير مستلم: نص = شبكة_استقبل(مقبول, 128)
    اطبع_نص("RECV")
    اطبع_نص(مستلم)
    اطبع_نص("CLOSE1")
    اطبع_عدد(شبكة_أغلق(عميل))
    اطبع_نص("CLOSE2")
    اطبع_عدد(شبكة_أغلق(عميل))
    متغير _c3: عدد = شبكة_أغلق(مقبول)
    متغير _c4: عدد = شبكة_أغلق(خادم)

    متغير ق: مؤشر = قفل_عدد_جديد(10)
    اطبع_نص("MUTEX1")
    اطبع_عدد(قفل_عدد_احصل(ق))
    اطبع_نص("MUTEX2")
    اطبع_عدد(قفل_عدد_أضف(ق, 32))
    قفل_عدد_عين(ق, 99)
    اطبع_نص("MUTEX3")
    اطبع_عدد(قفل_عدد_احصل(ق))
    قفل_عدد_حرر(ق)

    متغير قناة: مؤشر = قناة_عدد_جديدة(2)
    اطبع_نص("CH1")
    اطبع_عدد(قناة_عدد_أرسل(قناة, 10))
    اطبع_نص("CH2")
    اطبع_عدد(قناة_عدد_أرسل(قناة, 20))
    اطبع_نص("CH3")
    اطبع_عدد(قناة_عدد_أرسل(قناة, 30))
    اطبع_نص("CHLEN")
    اطبع_عدد(قناة_عدد_طول(قناة))
    اطبع_نص("CHRECV1")
    اطبع_عدد(قناة_عدد_استقبل(قناة))
    اطبع_نص("CHRECV2")
    اطبع_عدد(قناة_عدد_استقبل(قناة))
    قناة_عدد_أغلق(قناة)
    اطبع_نص("CHSEND_CLOSED")
    اطبع_عدد(قناة_عدد_أرسل(قناة, 99))
    قناة_عدد_حرر(قناة)

    متغير عداد: مؤشر = قفل_عدد_جديد(0)
    متغير نتيجة_تزامن: عدد = خيط_اختبار_تزامن(8, 25000, عداد)
    اطبع_نص("CONTENTION")
    اطبع_عدد(نتيجة_تزامن)
    اطبع_نص("COUNTER")
    اطبع_عدد(قفل_عدد_احصل(عداد))
    قفل_عدد_حرر(عداد)

    متغير خيط_نتيجة: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص + 1) }, 77)
    متغير انتظار: عدد = خيط_انتظر(خيط_نتيجة)
    اطبع_نص("THREAD_JOIN")
    اطبع_عدد(انتظار)

    متغير خلية: عدد = خلية_ملكية_جديدة(5)
    متغير حارس: عدد = خلية_ملكية_اقفل(خلية)
    متغير قيمة: عدد = خلية_ملكية_أضف(حارس, 7)
    اطبع_نص("OWNED_VALUE")
    اطبع_عدد(خلية_ملكية_اقرأ(حارس))
    اطبع_نص("OWNED_ADD")
    اطبع_عدد(قيمة)
    اطبع_نص("OWNED_OPEN")
    اطبع_عدد(خلية_ملكية_افتح(حارس))
    اطبع_نص("OWNED_RELEASE")
    اطبع_عدد(خلية_ملكية_حرر(خلية))
    رجع 0
}
"#;
    let expected_lines = expected(&[
        "LISTEN_OK",
        "SENT",
        "3",
        "RECV",
        "abc",
        "CLOSE1",
        "0",
        "CLOSE2",
        "-1",
        "MUTEX1",
        "10",
        "MUTEX2",
        "42",
        "MUTEX3",
        "99",
        "CH1",
        "0",
        "CH2",
        "0",
        "CH3",
        "-1",
        "CHLEN",
        "2",
        "CHRECV1",
        "10",
        "CHRECV2",
        "20",
        "CHSEND_CLOSED",
        "-1",
        "CONTENTION",
        "0",
        "COUNTER",
        "200000",
        "78",
        "THREAD_JOIN",
        "0",
        "OWNED_VALUE",
        "12",
        "OWNED_ADD",
        "1",
        "OWNED_OPEN",
        "1",
        "OWNED_RELEASE",
        "1",
    ]);
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 12", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines, expected_lines,
            "control 12 (arena={arena}): existing net/sync/thread surface changed\nstdout:\n{}",
            run.stdout
        );
    }
}
