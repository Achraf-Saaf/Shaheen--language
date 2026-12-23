//! P2/S4 (`--pkg` CLI) & P3/F2–F3 (generation-checked Winsock2 TCP + Mutex/Thread metadata)
//! end-to-end verification against `src/qamar/runtime.c`.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn run_sha(name: &str, source: &str) -> (i32, String, String) {
    let dir = tempfile::tempdir().expect("create tempdir");
    let src_path = dir.path().join(format!("{name}.sha"));
    fs::write(&src_path, source).expect("write source");

    let output = Command::new(shahin_bin())
        .arg(&src_path)
        .current_dir(dir.path())
        .env("SHAHIN_LLVM_PREFIX", std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| format!("{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc", env!("CARGO_MANIFEST_DIR"))))
        .env("SHAHIN_W64DEVKIT", std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))))
        .output()
        .expect("run shahin");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

#[test]
fn p3_tcp_loopback_roundtrip_and_stale_guard() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خادم: عدد = شبكة_استمع(0)
    متغير منفذ: عدد = شبكة_منفذ(خادم)
    إذا (منفذ > 0) {
        اطبع_نص("LISTEN_OK")
    }
    متغير عميل: عدد = شبكة_وصل("127.0.0.1", منفذ)
    متغير مقبول: عدد = شبكة_اقبل(خادم)
    اطبع_عدد(شبكة_أرسل(عميل, "مرحبا_tcp"))
    متغير مستلم: نص = شبكة_استقبل(مقبول, 128)
    اطبع_نص(مستلم)
    اطبع_عدد(شبكة_أغلق(عميل))
    اطبع_عدد(شبكة_أغلق(عميل))
    اطبع_عدد(شبكة_أغلق(مقبول))
    اطبع_عدد(شبكة_أغلق(خادم))
    رجع 0
}
"#;
    let (code, stdout, stderr) = run_sha("p3_tcp_loopback", src);
    assert_eq!(code, 0, "exit {code}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}");
    for expected in ["LISTEN_OK", "مرحبا_tcp", "0", "-1"] {
        assert!(
            stdout.contains(expected),
            "expected {expected:?} in stdout:\n{stdout}\nSTDERR:\n{stderr}"
        );
    }
}

#[test]
fn p3_mutex_and_thread_metadata() {
    let src = r#"
دالة رئيسية() -> عدد {
    إذا (خيط_عدد() >= 1) {
        اطبع_نص("CPU_OK")
    }
    إذا (خيط_معرف() > 0) {
        اطبع_نص("TID_OK")
    }
    متغير ق: مؤشر = قفل_عدد_جديد(10)
    اطبع_عدد(قفل_عدد_احصل(ق))
    اطبع_عدد(قفل_عدد_أضف(ق, 32))
    قفل_عدد_عين(ق, 99)
    اطبع_عدد(قفل_عدد_احصل(ق))
    قفل_عدد_حرر(ق)
    رجع 0
}
"#;
    let (code, stdout, stderr) = run_sha("p3_mutex_and_thread_metadata", src);
    assert_eq!(code, 0, "exit {code}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}");
    for expected in ["CPU_OK", "TID_OK", "10", "42", "99"] {
        assert!(
            stdout.contains(expected),
            "expected {expected:?} in stdout:\n{stdout}\nSTDERR:\n{stderr}"
        );
    }
}

#[test]
fn p2_s4_pkg_cli_init_add_list_info_and_build() {
    let dir = tempfile::tempdir().expect("tempdir");

    let init = Command::new(shahin_bin())
        .args(["--pkg", "init", "مشروع_تجريبي"])
        .current_dir(dir.path())
        .output()
        .expect("pkg init");
    assert_eq!(
        init.status.code(),
        Some(0),
        "pkg init stderr: {}",
        String::from_utf8_lossy(&init.stderr)
    );
    assert!(dir.path().join("shahin.toml").exists());
    assert!(dir.path().join("src").join("main.sha").exists());

    let add = Command::new(shahin_bin())
        .args(["--pkg", "add", "json_helper", "1.2.0"])
        .current_dir(dir.path())
        .output()
        .expect("pkg add");
    assert_eq!(add.status.code(), Some(0));

    let list = Command::new(shahin_bin())
        .args(["--pkg", "list"])
        .current_dir(dir.path())
        .output()
        .expect("pkg list");
    assert_eq!(list.status.code(), Some(0));
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("json_helper = \"1.2.0\""), "list: {list_out}");

    let info = Command::new(shahin_bin())
        .args(["--pkg", "info"])
        .current_dir(dir.path())
        .output()
        .expect("pkg info");
    assert_eq!(info.status.code(), Some(0));
    let info_out = String::from_utf8_lossy(&info.stdout);
    assert!(info_out.contains("مشروع_تجريبي"), "info: {info_out}");

    let build = Command::new(shahin_bin())
        .arg(dir.path().join("src").join("main.sha"))
        .current_dir(dir.path())
        .env("SHAHIN_LLVM_PREFIX", std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| format!("{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc", env!("CARGO_MANIFEST_DIR"))))
        .env("SHAHIN_W64DEVKIT", std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))))
        .output()
        .expect("compile generated main.sha");
    assert_eq!(
        build.status.code(),
        Some(0),
        "generated main.sha failed\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(String::from_utf8_lossy(&build.stdout).contains("مرحبا من شاهين"));
}
