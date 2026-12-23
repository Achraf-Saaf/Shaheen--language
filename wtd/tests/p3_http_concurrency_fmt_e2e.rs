//! P2/S4 (`--pkg build|test`), P3/F2–F3 (HTTP/1.1 loopback, socket timeout,
//! bounded thread-safe channel, real 8-thread OS contention proof), and P4
//! (`--fmt` / `--fmt --check` idempotent Arabic formatter) E2E tests.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn run_sha(name: &str, source: &str) -> (i32, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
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
fn p3_http_loopback_request_response_with_timeout() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير خادم: عدد = شبكة_استمع(0)
    متغير منفذ: عدد = شبكة_منفذ(خادم)
    اطبع_عدد(شبكة_مهلة(خادم, 2000))
    متغير عميل: عدد = شبكة_وصل("127.0.0.1", منفذ)
    اطبع_عدد(شبكة_مهلة(عميل, 2000))
    متغير مقبول: عدد = شبكة_اقبل(خادم)
    اطبع_عدد(شبكة_مهلة(مقبول, 2000))
    متغير _أرسل1: عدد = شبكة_أرسل(عميل, "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
    متغير طلب: نص = شبكة_استقبل(مقبول, 512)
    إذا (نص_يبدأ_ب(طلب, "GET /health HTTP/1.1")) {
        متغير _أرسل2: عدد = شبكة_أرسل(مقبول, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")
    }
    متغير رد: نص = شبكة_استقبل(عميل, 512)
    إذا (نص_يبدأ_ب(رد, "HTTP/1.1 200 OK")) {
        اطبع_نص("HTTP_200_OK")
    }
    إذا (نص_ينتهي_ب(رد, "OK")) {
        اطبع_نص("HTTP_BODY_OK")
    }
    متغير _c1: عدد = شبكة_أغلق(عميل)
    متغير _c2: عدد = شبكة_أغلق(مقبول)
    متغير _c3: عدد = شبكة_أغلق(خادم)
    رجع 0
}
"#;
    let (code, stdout, stderr) = run_sha("p3_http_loopback", src);
    assert_eq!(code, 0, "exit {code}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}");
    assert!(stdout.contains("HTTP_200_OK"), "STDOUT:\n{stdout}");
    assert!(stdout.contains("HTTP_BODY_OK"), "STDOUT:\n{stdout}");
}

#[test]
fn p3_channel_bounded_and_os_thread_contention_exact() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير قناة: مؤشر = قناة_عدد_جديدة(2)
    اطبع_عدد(قناة_عدد_أرسل(قناة, 10))
    اطبع_عدد(قناة_عدد_أرسل(قناة, 20))
    اطبع_عدد(قناة_عدد_أرسل(قناة, 30))
    اطبع_عدد(قناة_عدد_طول(قناة))
    اطبع_عدد(قناة_عدد_استقبل(قناة))
    اطبع_عدد(قناة_عدد_استقبل(قناة))
    قناة_عدد_أغلق(قناة)
    اطبع_عدد(قناة_عدد_أرسل(قناة, 99))
    قناة_عدد_حرر(قناة)

    متغير عداد: مؤشر = قفل_عدد_جديد(0)
    متغير نتيجة_تزامن: عدد = خيط_اختبار_تزامن(8, 25000, عداد)
    اطبع_عدد(نتيجة_تزامن)
    اطبع_عدد(قفل_عدد_احصل(عداد))
    قفل_عدد_حرر(عداد)
    رجع 0
}
"#;
    let (code, stdout, stderr) = run_sha("p3_channel_and_contention", src);
    assert_eq!(code, 0, "exit {code}\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}");
    for expected in ["10", "20", "-1", "200000"] {
        assert!(
            stdout.contains(expected),
            "expected {expected:?} in STDOUT:\n{stdout}\nSTDERR:\n{stderr}"
        );
    }
}

#[test]
fn p4_fmt_cli_and_p2_pkg_build_test() {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1) --fmt and --fmt --check
    let sha_path = dir.path().join("messy.sha");
    fs::write(
        &sha_path,
        "دالة رئيسية() -> عدد {\nاطبع_نص(\"جاهز\")   \nرجع 0\n}",
    )
    .expect("write messy.sha");

    let check_before = Command::new(shahin_bin())
        .args(["--fmt", sha_path.to_str().unwrap(), "--check"])
        .output()
        .expect("fmt check before");
    assert_eq!(check_before.status.code(), Some(1));

    let fmt_run = Command::new(shahin_bin())
        .args(["--fmt", sha_path.to_str().unwrap()])
        .output()
        .expect("fmt write");
    assert_eq!(fmt_run.status.code(), Some(0));

    let check_after = Command::new(shahin_bin())
        .args(["--fmt", sha_path.to_str().unwrap(), "--check"])
        .output()
        .expect("fmt check after");
    assert_eq!(check_after.status.code(), Some(0));

    let formatted = fs::read_to_string(&sha_path).expect("read formatted");
    assert!(formatted.contains("    اطبع_نص(\"جاهز\")"));

    // 2) --pkg init -> --pkg build -> --pkg test
    let pkg_dir = dir.path().join("app");
    fs::create_dir_all(&pkg_dir).expect("mkdir app");
    let init = Command::new(shahin_bin())
        .args(["--pkg", "init", "تطبيق"])
        .current_dir(&pkg_dir)
        .output()
        .expect("pkg init");
    assert_eq!(init.status.code(), Some(0));

    let build = Command::new(shahin_bin())
        .args(["--pkg", "build"])
        .current_dir(&pkg_dir)
        .env("SHAHIN_LLVM_PREFIX", std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| format!("{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc", env!("CARGO_MANIFEST_DIR"))))
        .env("SHAHIN_W64DEVKIT", std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))))
        .output()
        .expect("pkg build");
    assert_eq!(
        build.status.code(),
        Some(0),
        "pkg build failed\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(String::from_utf8_lossy(&build.stdout).contains("مرحبا من شاهين"));

    let tests_dir = pkg_dir.join("tests");
    fs::create_dir_all(&tests_dir).expect("mkdir tests");
    fs::write(
        tests_dir.join("math_test.sha"),
        "دالة رئيسية() -> عدد {\n    إذا (2 + 2 == 4) {\n        رجع 0\n    }\n    رجع 1\n}\n",
    )
    .expect("write math_test.sha");

    let pkg_test = Command::new(shahin_bin())
        .args(["--pkg", "test"])
        .current_dir(&pkg_dir)
        .env("SHAHIN_LLVM_PREFIX", std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| format!("{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc", env!("CARGO_MANIFEST_DIR"))))
        .env("SHAHIN_W64DEVKIT", std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))))
        .output()
        .expect("pkg test");
    assert_eq!(
        pkg_test.status.code(),
        Some(0),
        "pkg test failed\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&pkg_test.stdout),
        String::from_utf8_lossy(&pkg_test.stderr)
    );
    assert!(String::from_utf8_lossy(&pkg_test.stdout).contains("1 ناجح، 0 فاشل"));
}
