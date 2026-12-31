//! S4 (`AO-RUNTIME-SOUNDNESS-01`) - an impl method must carry a canonical return type.
//!
//! Measured defect: `tests/features/test_auto_deref.sha` panicked the compiler with exit 101:
//!
//! `text
//! panicked at src\\mir_to_ir.rs:2223:
//! M1-ABI-AUTHORITY: no canonical return type recorded for function Some("...x23...")
//! ``
//!
//! The name decodes to the impl method `<struct>#<method>`. Its AST declaration may omit the
//! return annotation, while semantic analysis still has the canonical method signature.
//! MIR lowering must copy the registered type onto `MirFunction`; codegen must not guess.
//!
//! The cell runs the real binary: exit 101 is the Rust panic code, so a regression fails here.
//!
//! Arabic Script is embedded as `esc` escapes so this file stays ASCII-only.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[path = "common/timeouts.rs"]
mod timeouts;

const S4_IMPL_METHOD_AUTO_DEREF: &str = "\u{647}\u{64a}\u{643}\u{644} \u{646}\u{642}\u{637}\u{629} {
    \u{633}: \u{639}\u{62f}\u{62f},
    \u{635}: \u{639}\u{62f}\u{62f}
}

\u{62a}\u{646}\u{641}\u{64a}\u{630} \u{646}\u{642}\u{637}\u{629} {
    \u{62f}\u{627}\u{644}\u{629} \u{627}\u{62c}\u{645}\u{639}(\u{630}\u{627}\u{62a}) -> \u{639}\u{62f}\u{62f} {
        \u{631}\u{62c}\u{639} \u{630}\u{627}\u{62a}.\u{633} + \u{630}\u{627}\u{62a}.\u{635}
    }
}

\u{62f}\u{627}\u{644}\u{629} \u{631}\u{626}\u{64a}\u{633}\u{64a}\u{629}() {
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{646} = \u{646}\u{642}\u{637}\u{629} { \u{633}: 10, \u{635}: 20 }
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{645}\u{631}\u{62c}\u{639}_\u{646} = &\u{646}

    // \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631} \u{627}\u{644}\u{648}\u{635}\u{648}\u{644} \u{644}\u{644}\u{62d}\u{642}\u{644} \u{639}\u{628}\u{631} \u{627}\u{644}\u{645}\u{631}\u{62c}\u{639} (\u{641}\u{643} \u{645}\u{631}\u{627}\u{62c}\u{639} \u{62a}\u{644}\u{642}\u{627}\u{626}\u{64a})
    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{645}\u{631}\u{62c}\u{639}_\u{646}.\u{633}) // \u{64a}\u{62c}\u{628} \u{623}\u{646} \u{64a}\u{637}\u{628}\u{639} 10

    // \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631} \u{627}\u{633}\u{62a}\u{62f}\u{639}\u{627}\u{621} \u{62f}\u{627}\u{644}\u{629} \u{639}\u{628}\u{631} \u{627}\u{644}\u{645}\u{631}\u{62c}\u{639} (\u{641}\u{643} \u{645}\u{631}\u{627}\u{62c}\u{639} \u{62a}\u{644}\u{642}\u{627}\u{626}\u{64a})
    \u{627}\u{637}\u{628}\u{639}_\u{639}\u{62f}\u{62f}(\u{645}\u{631}\u{62c}\u{639}_\u{646}.\u{627}\u{62c}\u{645}\u{639}()) // \u{64a}\u{62c}\u{628} \u{623}\u{646} \u{64a}\u{637}\u{628}\u{639} 30
}
";

fn run_program(dir: &Path, file: &str, src: &str) -> (String, Option<i32>) {
    let path = dir.join(file);
    std::fs::write(&path, src).expect("write cell");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("run shahin");
    let mut child_stdout = child.stdout.take().expect("stdout");
    let mut child_stderr = child.stderr.take().expect("stderr");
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
    let timeout = timeouts::compile_timeout();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() > timeout {
                    timed_out = true;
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
    let mut combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out_buf),
        String::from_utf8_lossy(&err_buf)
    );
    if timed_out {
        combined.push_str("\n[TIMEOUT]\n");
    }
    (combined, status.and_then(|s| s.code()))
}

#[test]
fn s4_impl_method_reaches_codegen_with_a_return_type() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (out, code) = run_program(dir.path(), "s4_auto_deref.sha", S4_IMPL_METHOD_AUTO_DEREF);
    assert!(
        !out.contains("panicked at"),
        "the compiler must not panic on an impl method:\n{out}"
    );
    assert_ne!(
        code,
        Some(101),
        "exit 101 is the Rust panic channel (pre-fix):\n{out}"
    );
    assert_eq!(
        code,
        Some(0),
        "the program must compile and run cleanly:\n{out}"
    );
}
