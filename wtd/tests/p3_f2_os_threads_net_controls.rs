//! P3/F2 — OS abstraction: real threads (`خيط_شغّل` / `خيط_انتظر`) and TCP
//! listen backlog headroom, including a small threaded HTTP/1.1 loopback
//! server under 32 concurrent clients.
//!
//! Frozen preregistration: docs/compiler/AO-P3-F2-OS-THREADS-NET-PREREG-01.md.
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

const CAPTURE_DIAGNOSTIC_NOTE: &str = "capture diagnostic expected";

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
                    // Kill the whole tree (the CLI may have spawned the
                    // compiled output executable); an orphaned blocked
                    // executable would otherwise keep running after the timeout.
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

// ─── Control 1 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_join_executes_worker_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| {
        اطبع_عدد(ص * 2 + 1)
        رجع ص + 1
    }, 20)
    إذا (خ > 0) {
        اطبع_نص("SPAWN_OK")
    }
    متغير ن: عدد = خيط_انتظر(خ)
    اطبع_نص("JOIN_RESULT")
    اطبع_عدد(ن)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 1", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert!(
            lines.iter().any(|l| l == "41"),
            "control 1 (arena={arena}): worker output 41 missing\nstdout:\n{}",
            run.stdout
        );
        assert!(
            lines.iter().any(|l| l == "SPAWN_OK"),
            "control 1 (arena={arena}): SPAWN_OK missing\nstdout:\n{}",
            run.stdout
        );
        let pos = lines
            .iter()
            .position(|l| l == "JOIN_RESULT")
            .unwrap_or_else(|| {
                panic!(
                    "control 1 (arena={arena}): JOIN_RESULT missing\nstdout:\n{}",
                    run.stdout
                )
            });
        assert_eq!(
            lines.get(pos + 1).map(String::as_str),
            Some("0"),
            "control 1 (arena={arena}): join must return 0\nstdout:\n{}",
            run.stdout
        );
        for decl in [
            "declare i64 @shahin_thread_spawn(i8*, i64)",
            "declare i64 @shahin_thread_join(i64)",
        ] {
            assert!(
                case.ir.lines().any(|l| l.trim() == decl),
                "control 1 (arena={arena}): missing exact `{decl}` in IR:\n{}",
                case.ir
            );
        }
        assert!(
            case.ir
                .lines()
                .any(|l| l.trim_start().starts_with("define ") && l.contains("@w_closure_")),
            "control 1 (arena={arena}): worker closure definition missing in IR:\n{}",
            case.ir
        );
        assert!(
            case.ir
                .lines()
                .any(|l| l.contains("call i64 @shahin_thread_spawn(i8* @w_closure_")),
            "control 1 (arena={arena}): spawn call must pass closure function pointer in IR:\n{}",
            case.ir
        );
    }
}

// ─── Control 2 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_join_handle_validation_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| {
        رجع ص + 1
    }, 7)
    اطبع_نص("FIRST_JOIN")
    اطبع_عدد(خيط_انتظر(خ))
    اطبع_نص("ZERO_JOIN")
    اطبع_عدد(خيط_انتظر(0))
    اطبع_نص("NEG_JOIN")
    اطبع_عدد(خيط_انتظر(-1))
    اطبع_نص("UNKNOWN_JOIN")
    اطبع_عدد(خيط_انتظر(6488069))
    اطبع_نص("REJOIN")
    اطبع_عدد(خيط_انتظر(خ))
    رجع 0
}
"#;
    let expected = [
        "FIRST_JOIN",
        "0",
        "ZERO_JOIN",
        "-1",
        "NEG_JOIN",
        "-1",
        "UNKNOWN_JOIN",
        "-1",
        "REJOIN",
        "-1",
    ];
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 2", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines,
            expected.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "control 2 (arena={arena}): unexpected join results\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 3 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_rejects_capturing_closure_both_routes() {
    let borrow_src = r#"
دالة رئيسية() -> عدد {
    متغير ع: عدد = 5
    متغير خ: عدد = خيط_شغّل(|ص: عدد| {
        اطبع_عدد(ع + ص)
    }, 1)
    متغير ن: عدد = خيط_انتظر(خ)
    رجع 0
}
"#;
    let move_src = r#"
دالة رئيسية() -> عدد {
    متغير ع: عدد = 5
    متغير خ: عدد = خيط_شغّل(نقل |ص: عدد| {
        اطبع_عدد(ع + ص)
    }, 1)
    متغير ن: عدد = خيط_انتظر(خ)
    رجع 0
}
"#;
    for (label, src) in [("capture-borrow", borrow_src), ("capture-move", move_src)] {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let case = compile_in(dir.path(), arena, src, &[], timeouts::compile_timeout());
            assert!(
                !case.compile.timed_out,
                "{label} (arena={arena}): compile timed out"
            );
            assert_ne!(
                case.compile.code,
                Some(0),
                "{label} (arena={arena}): capturing closure must be rejected fail-closed\n{}",
                case.compile.combined()
            );
            assert!(
                !case.exe_exists,
                "{label} (arena={arena}): output.exe must not exist on rejection"
            );
            let combined = case.compile.combined();
            let has_capture_diag = combined.contains("ملتقطة")
                || combined.contains("التقاط")
                || combined.to_lowercase().contains("capture")
                || combined.contains("نقل");
            assert!(
                has_capture_diag,
                "{label} (arena={arena}): {CAPTURE_DIAGNOSTIC_NOTE}\n{combined}"
            );
        }
    }
}

// ─── Control 4 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_rejects_invalid_closure_and_call_shapes_both_routes() {
    let cases: Vec<(&str, &str)> = vec![
        (
            "closure-stored-in-local",
            r#"
دالة رئيسية() -> عدد {
    متغير د = |ص: عدد| { اطبع_عدد(ص) }
    متغير خ: عدد = خيط_شغّل(د, 5)
    رجع 0
}
"#,
        ),
        (
            "zero-parameter-closure",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|| { اطبع_نص("x") }, 5)
    رجع 0
}
"#,
        ),
        (
            "two-parameter-closure",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد, س: عدد| { اطبع_عدد(ص) }, 5)
    رجع 0
}
"#,
        ),
        (
            "three-parameter-closure",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد, س: عدد, ع: عدد| { اطبع_عدد(ص) }, 5)
    رجع 0
}
"#,
        ),
        (
            "non-numeric-parameter",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: نص| { اطبع_نص(ص) }, 5)
    رجع 0
}
"#,
        ),
        (
            "non-numeric-second-argument",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص) }, "نص")
    رجع 0
}
"#,
        ),
        (
            "non-closure-first-argument",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(5, 5)
    رجع 0
}
"#,
        ),
        (
            "spawn-zero-args",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل()
    رجع 0
}
"#,
        ),
        (
            "spawn-one-arg",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص) })
    رجع 0
}
"#,
        ),
        (
            "spawn-three-args",
            r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص) }, 5, 6)
    رجع 0
}
"#,
        ),
        (
            "join-zero-args",
            r#"
دالة رئيسية() -> عدد {
    متغير ن: عدد = خيط_انتظر()
    رجع 0
}
"#,
        ),
        (
            "join-two-args",
            r#"
دالة رئيسية() -> عدد {
    متغير ن: عدد = خيط_انتظر(1, 2)
    رجع 0
}
"#,
        ),
    ];
    for (label, src) in cases {
        for arena in [false, true] {
            assert_rejected(label, arena, src);
        }
    }
}

// ─── Control 5 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_accepts_omitted_numeric_param_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ1: عدد = خيط_شغّل(|ص| {
        اطبع_عدد(ص * 3)
    }, 7)
    متغير خ2: عدد = خيط_شغّل(|ص: عدد| {
        اطبع_عدد(ص + 5)
    }, 11)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    اطبع_نص("JOIN1")
    اطبع_عدد(ن1)
    اطبع_نص("JOIN2")
    اطبع_عدد(ن2)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 5", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines.len(),
            6,
            "control 5 (arena={arena}): unexpected output\nstdout:\n{}",
            run.stdout
        );
        let mut worker_vals = vec![lines[0].clone(), lines[1].clone()];
        worker_vals.sort();
        assert_eq!(
            worker_vals,
            vec!["16".to_string(), "21".to_string()],
            "control 5 (arena={arena}): worker outputs wrong\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            lines[2..],
            ["JOIN1", "0", "JOIN2", "0"],
            "control 5 (arena={arena}): joins must be 0\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 6 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_real_multithread_mutex_counter_both_routes() {
    // Each worker converts its numeric argument (the shared mutex address) via
    // مؤشر_من and performs the frozen 25,000 increments through قفل_عدد_أضف;
    // eight real OS threads therefore contribute exactly 200,000.
    let src = r#"
دالة رئيسية() -> عدد {
    متغير عداد: مؤشر = قفل_عدد_جديد(0)
    متغير عنوان: عدد = مؤشر_إلى_عدد(عداد)
    متغير خ0: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ1: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ2: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ3: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ4: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ5: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ6: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير خ7: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 25000) }, عنوان)
    متغير ن0: عدد = خيط_انتظر(خ0)
    متغير ن1: عدد = خيط_انتظر(خ1)
    متغير ن2: عدد = خيط_انتظر(خ2)
    متغير ن3: عدد = خيط_انتظر(خ3)
    متغير ن4: عدد = خيط_انتظر(خ4)
    متغير ن5: عدد = خيط_انتظر(خ5)
    متغير ن6: عدد = خيط_انتظر(خ6)
    متغير ن7: عدد = خيط_انتظر(خ7)
    اطبع_نص("JOIN_SUM")
    اطبع_عدد(ن0 + ن1 + ن2 + ن3 + ن4 + ن5 + ن6 + ن7)
    اطبع_نص("FINAL_COUNTER")
    اطبع_عدد(قفل_عدد_احصل(عداد))
    قفل_عدد_حرر(عداد)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 6", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines,
            vec!["JOIN_SUM", "0", "FINAL_COUNTER", "200000"],
            "control 6 (arena={arena}): concurrent counter/joins wrong\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 7 ───────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_sequential_slot_reuse_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير عداد: مؤشر = قفل_عدد_جديد(0)
    متغير عنوان: عدد = مؤشر_إلى_عدد(عداد)
    متغير دور: عدد = 0
    متغير failures: عدد = 0
    بينما (دور < 300) {
        متغير خ: عدد = خيط_شغّل(|ص: عدد| { قفل_عدد_أضف(مؤشر_من(ص), 1) }, عنوان)
        إذا (خ <= 0) {
            failures = failures + 1
        }
        متغير ن: عدد = خيط_انتظر(خ)
        إذا (ن != 0) {
            failures = failures + 1
        }
        إذا (خيط_انتظر(خ) != -1) {
            failures = failures + 1
        }
        دور = دور + 1
    }
    اطبع_نص("REUSE_FAILURES")
    اطبع_عدد(failures)
    اطبع_نص("REUSE_COUNTER")
    اطبع_عدد(قفل_عدد_احصل(عداد))
    قفل_عدد_حرر(عداد)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 7", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines,
            vec!["REUSE_FAILURES", "0", "REUSE_COUNTER", "300"],
            "control 7 (arena={arena}): slot reuse/double-join counters wrong\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 8 ───────────────────────────────────────────────────────────
fn http_server_under_load_source() -> String {
    let client_closure = r#"|ص: عدد| {
        متغير س: عدد = شبكة_وصل("127.0.0.1", ص)
        شبكة_مهلة(س, 2000)
        شبكة_أرسل(س, "GET /hello HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        متغير رد: نص = شبكة_استقبل(س, 512)
        اطبع_نص(رد)
        شبكة_أغلق(س)
    }"#;
    let server_closure = r#"|ص: عدد| {
        شبكة_استقبل(ص, 512)
        شبكة_أرسل(ص, "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nHELLO")
        شبكة_أغلق(ص)
    }"#;
    let mut src = String::new();
    src.push_str("دالة رئيسية() -> عدد {\n");
    src.push_str("    متغير خادم: عدد = شبكة_استمع(0)\n");
    src.push_str("    متغير منفذ: عدد = شبكة_منفذ(خادم)\n");
    src.push_str("    اطبع_نص(\"PORT\")\n");
    src.push_str("    اطبع_عدد(منفذ)\n");
    for i in 0..32 {
        src.push_str(&format!(
            "    متغير c{i}: عدد = خيط_شغّل({client_closure}, منفذ)\n"
        ));
    }
    src.push_str("    وقت_نوم(300)\n");
    for i in 0..32 {
        src.push_str(&format!("    متغير a{i}: عدد = شبكة_اقبل(خادم)\n"));
        src.push_str(&format!(
            "    متغير w{i}: عدد = خيط_شغّل({server_closure}, a{i})\n"
        ));
    }
    src.push_str("    متغير server_fails: عدد = 0\n");
    for i in 0..32 {
        src.push_str(&format!(
            "    إذا (خيط_انتظر(w{i}) != 0) {{ server_fails = server_fails + 1 }}\n"
        ));
    }
    for i in 0..32 {
        src.push_str(&format!(
            "    إذا (خيط_انتظر(c{i}) != 0) {{ server_fails = server_fails + 1 }}\n"
        ));
    }
    src.push_str("    متغير _غلق: عدد = شبكة_أغلق(خادم)\n");
    src.push_str("    اطبع_نص(\"SERVER_JOIN_FAILURES\")\n");
    src.push_str("    اطبع_عدد(server_fails)\n");
    src.push_str("    اطبع_نص(\"SERVER_DONE\")\n");
    src.push_str("    رجع 0\n}\n");
    src
}

#[test]
fn p3_f2_http_server_under_load_32_clients_both_routes() {
    let src = http_server_under_load_source();
    for arena in [false, true] {
        let case = compile_and_run(arena, &src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 8", arena, &case);
        let run = case.run.as_ref().unwrap();
        assert!(
            run.stdout.contains("PORT"),
            "control 8 (arena={arena}): PORT marker missing\nstdout:\n{}",
            run.stdout
        );
        let ok_count = run.stdout.matches("HTTP/1.1 200 OK").count();
        assert_eq!(
            ok_count, 32,
            "control 8 (arena={arena}): expected 32 HTTP 200 responses, got {ok_count}\nstdout:\n{}",
            run.stdout
        );
        let body_count = run.stdout.matches("HELLO").count();
        assert_eq!(
            body_count, 32,
            "control 8 (arena={arena}): expected 32 HELLO bodies, got {body_count}\nstdout:\n{}",
            run.stdout
        );
        let lines = clean_lines(&run.stdout);
        let pos = lines
            .iter()
            .position(|l| l == "SERVER_JOIN_FAILURES")
            .unwrap_or_else(|| {
                panic!(
                    "control 8 (arena={arena}): SERVER_JOIN_FAILURES missing\nstdout:\n{}",
                    run.stdout
                )
            });
        assert_eq!(
            lines.get(pos + 1).map(String::as_str),
            Some("0"),
            "control 8 (arena={arena}): every worker/client join must return 0\nstdout:\n{}",
            run.stdout
        );
        assert!(
            lines.iter().any(|l| l == "SERVER_DONE"),
            "control 8 (arena={arena}): SERVER_DONE missing\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 9 ───────────────────────────────────────────────────────────
fn backlog_headroom_source() -> String {
    let client_closure = r#"|ص: عدد| {
        اطبع_عدد(شبكة_وصل("127.0.0.1", ص))
    }"#;
    let mut src = String::new();
    src.push_str("دالة رئيسية() -> عدد {\n");
    src.push_str("    متغير خادم: عدد = شبكة_استمع(0)\n");
    src.push_str("    متغير منفذ: عدد = شبكة_منفذ(خادم)\n");
    src.push_str("    اطبع_نص(\"PORT\")\n");
    src.push_str("    اطبع_عدد(منفذ)\n");
    for i in 0..32 {
        src.push_str(&format!(
            "    متغير c{i}: عدد = خيط_شغّل({client_closure}, منفذ)\n"
        ));
    }
    src.push_str("    وقت_نوم(2000)\n");
    src.push_str("    متغير server_fails: عدد = 0\n");
    for i in 0..32 {
        src.push_str(&format!(
            "    إذا (خيط_انتظر(c{i}) != 0) {{ server_fails = server_fails + 1 }}\n"
        ));
    }
    src.push_str("    اطبع_نص(\"BACKLOG_JOIN_FAILURES\")\n");
    src.push_str("    اطبع_عدد(server_fails)\n");
    src.push_str("    اطبع_نص(\"BACKLOG_DONE\")\n");
    src.push_str("    رجع 0\n}\n");
    src
}

#[test]
fn p3_f2_tcp_backlog_headroom_32_pending_both_routes() {
    let src = backlog_headroom_source();
    for arena in [false, true] {
        let case = compile_and_run(arena, &src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 9", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert!(
            lines.len() >= 3 && lines[0] == "PORT",
            "control 9 (arena={arena}): PORT marker missing\nstdout:\n{}",
            run.stdout
        );
        let port: u16 = lines[1]
            .parse()
            .unwrap_or_else(|_| panic!("control 9 (arena={arena}): invalid port line"));
        assert!(port > 0, "control 9 (arena={arena}): port must be positive");
        let end = lines
            .iter()
            .position(|l| l == "BACKLOG_JOIN_FAILURES")
            .unwrap_or_else(|| {
                panic!(
                    "control 9 (arena={arena}): BACKLOG_JOIN_FAILURES missing\nstdout:\n{}",
                    run.stdout
                )
            });
        let handles = &lines[2..end];
        assert_eq!(
            handles.len(),
            32,
            "control 9 (arena={arena}): expected 32 connect results, got {}\nstdout:\n{}",
            handles.len(),
            run.stdout
        );
        let connected = handles
            .iter()
            .filter(|h| h.parse::<i64>().map(|n| n > 0).unwrap_or(false))
            .count();
        assert_eq!(
            connected, 32,
            "control 9 (arena={arena}): only {connected}/32 pending connects succeeded\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            lines.get(end + 1).map(String::as_str),
            Some("0"),
            "control 9 (arena={arena}): client joins must all return 0\nstdout:\n{}",
            run.stdout
        );
        assert!(
            lines.iter().any(|l| l == "BACKLOG_DONE"),
            "control 9 (arena={arena}): BACKLOG_DONE missing\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 10 ──────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_ir_contract_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خ: عدد = خيط_شغّل(|ص: عدد| { رجع ص + 1 }, 41)
    متغير ن: عدد = خيط_انتظر(خ)
    رجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let case = compile_in(
            dir.path(),
            arena,
            src,
            &["--stop-after", "ir"],
            timeouts::compile_timeout(),
        );
        assert!(
            !case.compile.timed_out,
            "control 10 (arena={arena}): compile timed out"
        );
        assert_eq!(
            case.compile.code,
            Some(0),
            "control 10 (arena={arena}): compile-only IR failed\n{}",
            case.compile.combined()
        );
        assert!(
            case.ir_exists,
            "control 10 (arena={arena}): IR file missing\n{}",
            case.compile.combined()
        );
        for decl in [
            "declare i64 @shahin_thread_spawn(i8*, i64)",
            "declare i64 @shahin_thread_join(i64)",
        ] {
            assert!(
                case.ir.lines().any(|l| l.trim() == decl),
                "control 10 (arena={arena}): missing exact `{decl}` in IR:\n{}",
                case.ir
            );
        }
        assert!(
            case.ir
                .lines()
                .any(|l| l.trim_start().starts_with("define ") && l.contains("@w_closure_")),
            "control 10 (arena={arena}): worker closure function definition missing:\n{}",
            case.ir
        );
        let spawn_line = case
            .ir
            .lines()
            .find(|l| l.contains("call i64 @shahin_thread_spawn("))
            .unwrap_or_else(|| {
                panic!(
                    "control 10 (arena={arena}): spawn call missing from IR:\n{}",
                    case.ir
                )
            });
        assert!(
            spawn_line.contains("i8* @w_closure_"),
            "control 10 (arena={arena}): spawn first argument must be the closure function pointer, got `{spawn_line}`"
        );
        assert!(
            !spawn_line.contains(".str") && !spawn_line.contains("strdup"),
            "control 10 (arena={arena}): closure name must never be passed as a string global: `{spawn_line}`"
        );
        assert!(
            case.ir
                .lines()
                .any(|l| l.contains("call i64 @shahin_thread_join(i64 ")),
            "control 10 (arena={arena}): join call missing from IR:\n{}",
            case.ir
        );
    }
}

// ─── Control 11 ──────────────────────────────────────────────────────────
#[test]
fn p3_f2_thread_spawn_argument_isolation_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير h0: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 10)
    متغير h1: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 11)
    متغير h2: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 12)
    متغير h3: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 13)
    متغير h4: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 14)
    متغير h5: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 15)
    متغير h6: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 16)
    متغير h7: عدد = خيط_شغّل(|ص: عدد| { اطبع_عدد(ص * 2) }, 17)
    متغير sum: عدد = خيط_انتظر(h0) + خيط_انتظر(h1) + خيط_انتظر(h2) + خيط_انتظر(h3) + خيط_انتظر(h4) + خيط_انتظر(h5) + خيط_انتظر(h6) + خيط_انتظر(h7)
    اطبع_نص("ISO_JOINS")
    اطبع_عدد(sum)
    رجع 0
}
"#;
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 11", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines.len(),
            10,
            "control 11 (arena={arena}): expected 8 worker lines + 2 markers\nstdout:\n{}",
            run.stdout
        );
        let mut worker_vals = lines[0..8].to_vec();
        worker_vals.sort();
        assert_eq!(
            worker_vals,
            vec![
                "20", "22", "24", "26", "28", "30", "32", "34"
            ]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
            "control 11 (arena={arena}): per-thread arguments were not isolated\nstdout:\n{}",
            run.stdout
        );
        assert_eq!(
            lines[8..],
            ["ISO_JOINS", "0"],
            "control 11 (arena={arena}): joins must all return 0\nstdout:\n{}",
            run.stdout
        );
    }
}

// ─── Control 12 ──────────────────────────────────────────────────────────
#[test]
fn p3_f2_existing_net_sync_surface_unaffected_both_routes() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خادم: عدد = شبكة_استمع(0)
    متغير منفذ: عدد = شبكة_منفذ(خادم)
    إذا (منفذ > 0) {
        اطبع_نص("LISTEN_OK")
    }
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
    رجع 0
}
"#;
    let expected = [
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
    ];
    for arena in [false, true] {
        let case = compile_and_run(arena, src, timeouts::compile_timeout());
        assert_compile_and_run_ok("control 12", arena, &case);
        let run = case.run.as_ref().unwrap();
        let lines = clean_lines(&run.stdout);
        assert_eq!(
            lines,
            expected.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "control 12 (arena={arena}): existing net/sync surface output changed\nstdout:\n{}",
            run.stdout
        );
    }
}

/// Linux guard for the POSIX timeout path: a forced timeout must kill the
/// whole spawned tree (the direct child AND any grandchild it started), not
/// just the direct child. Only runs on Linux, where the wrapper puts the child
/// in its own process group and sends SIGKILL to that group.
#[cfg(target_os = "linux")]
#[test]
fn forced_timeout_kills_spawned_process_tree() {
    let dir = tempfile::tempdir().expect("workspace");
    let pid_file = dir.path().join("grandchild.pid");
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(format!(
        "sleep 30 & echo $! > '{}'; wait",
        pid_file.display()
    ));
    let res = run_with_timeout(&mut cmd, Duration::from_millis(600));
    assert!(res.timed_out, "forced timeout did not fire");

    let raw = fs::read_to_string(&pid_file).expect("grandchild pid file");
    let grandchild: i32 = raw.trim().parse().expect("grandchild pid");

    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    // The grandchild must be gone (or a zombie, once reaped). Give the kernel
    // a moment to tear the process group down.
    let mut gone = false;
    for _ in 0..100 {
        match fs::read_to_string(format!("/proc/{grandchild}/stat")) {
            Err(_) => {
                gone = true;
                break;
            }
            Ok(stat) => {
                let state = stat
                    .rsplit_once(')')
                    .and_then(|(_, rest)| rest.split_whitespace().next())
                    .unwrap_or("");
                if state == "Z" {
                    gone = true;
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !gone {
        unsafe {
            kill(grandchild, 9);
        }
        panic!("grandchild process {grandchild} survived the timeout kill");
    }
}
