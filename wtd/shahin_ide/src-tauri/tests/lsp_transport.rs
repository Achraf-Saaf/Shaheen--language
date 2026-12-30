//! P4/S3 — M2 IDE transport controls.
//!
//! Frozen contract: docs/compiler/AO-P4-S3-IDE-TRANSPORT-PREREG-01.md.
//! Process-level controls spawn the REAL `shahin-lsp` resolved through the
//! same resolver under test; framing edge cases use a purpose-built mock
//! sidecar compiled once by `rustc` (control 12/13 need a hostile peer the
//! real server cannot be).

use serde_json::{json, Value};
use shahin_ide_lib::lsp_client::{
    resolve_sidecar, LspClient, LspManager, NotifySink, SidecarSource,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn debug_sidecar() -> PathBuf {
    repo_root().join("target/debug/shahin-lsp.exe")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shahin_ide_lsp_{tag}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

/// Collect every event the manager emits: `(event_name, payload)`.
fn event_channel() -> (NotifySink, Receiver<(String, Value)>) {
    let (tx, rx) = channel::<(String, Value)>();
    let sink: NotifySink = Arc::new(move |event, payload| {
        let _ = tx.send((event.to_string(), payload));
    });
    (sink, rx)
}

fn wait_event(
    rx: &Receiver<(String, Value)>,
    pred: impl Fn(&(String, Value)) -> bool,
    what: &str,
) -> (String, Value) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {what}");
        match rx.recv_timeout(remaining.min(Duration::from_millis(250))) {
            Ok(ev) if pred(&ev) => return ev,
            Ok(_) => continue,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => panic!("event sink disconnected"),
        }
    }
}

// ── 1.1 resolution ────────────────────────────────────────────────────────

#[test]
fn p4s3_resolve_explicit_override_wins() {
    let sidecar = debug_sidecar();
    assert!(sidecar.is_file(), "debug sidecar must exist: {}", sidecar.display());
    let r = resolve_sidecar(Some(sidecar.as_os_str()), &repo_root(), None).unwrap();
    assert_eq!(r.source, SidecarSource::Explicit);
    assert_eq!(r.path, sidecar);
}

#[test]
fn p4s3_resolve_explicit_missing_fails_loudly() {
    let missing = repo_root().join("target/debug/definitely-not-here.exe");
    let err = resolve_sidecar(Some(missing.as_os_str()), &repo_root(), None)
        .expect_err("a bad explicit override must fail, not fall back");
    assert!(err.contains("SHAHIN_LSP_BIN"), "{err}");
}

#[test]
fn p4s3_resolve_target_debug_then_release() {
    // Real tree: debug wins.
    let r = resolve_sidecar(None, &repo_root(), None).unwrap();
    assert_eq!(r.source, SidecarSource::TargetDebug, "{r:?}");

    // Synthetic trees prove ordering independent of the real build.
    let root = temp_dir("resolve_order");
    let dbg = root.join("target/debug/shahin-lsp.exe");
    let rel = root.join("target/release/shahin-lsp.exe");
    write_file(&dbg, "x");
    write_file(&rel, "x");
    let r = resolve_sidecar(None, &root, None).unwrap();
    assert_eq!(r.source, SidecarSource::TargetDebug, "{r:?}");
    fs::remove_file(&dbg).unwrap();
    let r = resolve_sidecar(None, &root, None).unwrap();
    assert_eq!(r.source, SidecarSource::TargetRelease, "{r:?}");
}

#[test]
fn p4s3_resolve_bundled_last_and_requires_file() {
    let root = temp_dir("resolve_bundled"); // no target/ at all
    let bundled = root.join("resources/shahin-lsp.exe");
    write_file(&bundled, "x");
    let r = resolve_sidecar(None, &root, Some(&bundled)).unwrap();
    assert_eq!(r.source, SidecarSource::Bundled, "{r:?}");

    // Bundled candidate that is not a file is skipped → hard error.
    let ghost = root.join("resources/nope.exe");
    let err = resolve_sidecar(None, &root, Some(&ghost))
        .expect_err("nothing resolvable must error");
    assert!(err.contains("not found"), "{err}");
}

// ── mock sidecar (controls 12/13) ─────────────────────────────────────────

const MOCK_RS: &str = r##"
use std::io::{self, Read, Write};
fn main() {
    // Wait until the client's initialize request arrives, then answer id=1.
    let needle = b"\"method\":\"initialize\"";
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match io::stdin().read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(needle.len()).any(|w| w == needle)
                    || buf.len() > 65536
                {
                    break;
                }
            }
        }
    }
    let stdout = io::stdout();
    let mut o = stdout.lock();
    // 1) well-formed frame, non-JSON body → reader must skip it
    o.write_all(b"Content-Length: 8\r\n\r\nNOTJSON!").unwrap();
    // 2) garbage header → reader must drop through the terminator
    o.write_all(b"this is not a frame\r\n\r\n").unwrap();
    // 3) the valid response the client is waiting for — P4/S8: carries
    // serverInfo.version="1.2.3" so the version handshake can pass against
    // the staged fake `shahin.exe` (prints "shahin 1.2.3").
    let body = br#"{"jsonrpc":"2.0","id":1,"result":{"capabilities":{"mocked":true},"serverInfo":{"name":"mock","version":"1.2.3"}}}"#;
    write!(o, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
    o.write_all(body).unwrap();
    o.flush().unwrap();
    eprintln!("mock-stderr-marker-1");
    eprintln!("mock-stderr-marker-2");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}
"##;

/// Fake compiler binary for the P4/S8 handshake: `shahin --version`
/// prints "shahin 1.2.3" and exits — enough for `verify_version_pair`.
const FAKE_SHAHIN_RS: &str = r##"
fn main() {
    println!("shahin 1.2.3");
}
"##;

fn rustc_build(src: &Path, exe: &Path) {
    let status = Command::new("rustc")
        .args(["-O", "-o"])
        .arg(exe)
        .arg(src)
        .status()
        .expect("rustc must be on PATH to build the mock sidecar");
    assert!(status.success(), "mock sidecar build failed: {status}");
}

/// Serializes the shared per-pid mock build dir: tests run on threads and
/// two concurrent `rustc -o mock_lsp.exe` invocations race on the output.
static MOCK_BUILD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn mock_sidecar() -> PathBuf {
    let _guard = MOCK_BUILD_LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("shahin_lsp_mock_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("mock_lsp.rs");
    let exe = dir.join("mock_lsp.exe");
    if !exe.is_file() {
        fs::write(&src, MOCK_RS).unwrap();
        rustc_build(&src, &exe);
    }
    // P4/S8: the handshake probes `<sidecar_dir>/shahin.exe --version`.
    // Stage the fake compiler sibling once so mock-based manager.start
    // calls satisfy the pair check (serverInfo 1.2.3 == "shahin 1.2.3").
    let shahin_src = dir.join("fake_shahin.rs");
    let shahin_exe = dir.join("shahin.exe");
    if !shahin_exe.is_file() {
        fs::write(&shahin_src, FAKE_SHAHIN_RS).unwrap();
        rustc_build(&shahin_src, &shahin_exe);
    }
    exe
}

/// A mock sidecar whose `serverInfo.version` is `server_version`, in its
/// own directory. `with_shahin` stages the fake `shahin.exe` sibling
/// (always reporting "shahin 1.2.3").
fn mock_sidecar_versioned(tag: &str, server_version: &str, with_shahin: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shahin_lsp_mock_{tag}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("mock_lsp.rs");
    let exe = dir.join("mock_lsp.exe");
    let text = MOCK_RS.replace(
        "\"version\":\"1.2.3\"",
        &format!("\"version\":\"{server_version}\""),
    );
    // For a non-default version this proves the substitution landed; for
    // "1.2.3" it is trivially true (the placeholder IS the default).
    assert!(
        text.contains(server_version),
        "version substitution must land in MOCK_RS"
    );
    fs::write(&src, text).unwrap();
    rustc_build(&src, &exe);
    if with_shahin {
        let shahin_src = dir.join("fake_shahin.rs");
        let shahin_exe = dir.join("shahin.exe");
        fs::write(&shahin_src, FAKE_SHAHIN_RS).unwrap();
        rustc_build(&shahin_src, &shahin_exe);
    }
    exe
}

// ── 1.2/1.3/1.4 process-level controls against the real sidecar ──────────

const BAD_SRC: &str = "دالة main() {\n    اطبع(كلب)\n    ارجع 0\n}\n";
const CLEAN_SRC: &str = "دالة main() -> عدد {\n    ارجع 0\n}\n";

fn started_manager(tag: &str) -> (LspManager, PathBuf, Receiver<(String, Value)>) {
    let ws = temp_dir(tag);
    let (sink, rx) = event_channel();
    let manager = LspManager::new(sink);
    let result = manager
        .start(ws.to_str().unwrap(), None, &repo_root(), None)
        .expect("lsp_start must succeed against the real sidecar");
    assert_eq!(result["state"], json!("ready"), "{result}");
    assert!(result["capabilities"].is_object(), "{result}");
    (manager, ws, rx)
}

#[test]
fn p4s3_spawn_initialize_capabilities_clean_shutdown() {
    let (manager, _ws, rx) = started_manager("init");
    // Status lifecycle events were emitted: starting → ready.
    let mut saw_starting = false;
    let mut saw_ready = false;
    while let Ok((event, payload)) = rx.try_recv() {
        if event == "lsp://status" {
            match payload["state"].as_str() {
                Some("starting") => saw_starting = true,
                Some("ready") => saw_ready = true,
                _ => {}
            }
        }
    }
    assert!(saw_starting && saw_ready, "status events missing");

    let status = manager.status();
    assert_eq!(status["state"], json!("ready"), "{status}");

    manager.stop().unwrap();
    assert_eq!(manager.status()["state"], json!("stopped"));
}

#[test]
fn p4s3_did_open_publishes_diagnostics_event() {
    let (manager, ws, rx) = started_manager("diag");
    let file = ws.join("bad.sha");
    write_file(&file, BAD_SRC);

    manager.did_open("bad.sha", BAD_SRC).unwrap();

    let (_, params) = wait_event(
        &rx,
        |(e, p)| {
            e == "lsp://diagnostics"
                && p["diagnostics"]
                    .as_array()
                    .is_some_and(|d| {
                        d.iter().any(|x| x["code"] == json!("E-UNKNOWN-NAME"))
                    })
        },
        "publishDiagnostics with E-UNKNOWN-NAME",
    );
    assert!(params["uri"].as_str().unwrap().ends_with("bad.sha"));
    manager.stop().unwrap();
}

#[test]
fn p4s3_did_change_clears_and_republishes() {
    let (manager, ws, rx) = started_manager("change");
    let file = ws.join("doc.sha");
    write_file(&file, BAD_SRC);
    manager.did_open("doc.sha", BAD_SRC).unwrap();

    // First publication: non-empty diagnostics.
    let (_, first) = wait_event(
        &rx,
        |(e, p)| {
            e == "lsp://diagnostics"
                && p["uri"].as_str().is_some_and(|u| u.ends_with("doc.sha"))
                && p["diagnostics"].as_array().is_some_and(|d| !d.is_empty())
        },
        "initial diagnostics",
    );
    let uri = first["uri"].clone();

    manager.did_change("doc.sha", CLEAN_SRC).unwrap();
    let (_, second) = wait_event(
        &rx,
        |(e, p)| {
            e == "lsp://diagnostics" && p["uri"] == uri && p["diagnostics"] == json!([])
        },
        "cleared diagnostics",
    );
    assert_eq!(second["diagnostics"], json!([]));
    manager.stop().unwrap();
}

#[test]
fn p4s3_request_after_shutdown_errors_never_hangs() {
    let exe = debug_sidecar();
    let sink: NotifySink = Arc::new(|_, _| {});
    let exit_fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let exit_fired_c = Arc::clone(&exit_fired);
    let client = LspClient::spawn(
        &exe,
        sink,
        Arc::new(move || {
            exit_fired_c.store(true, std::sync::atomic::Ordering::SeqCst)
        }),
    )
    .unwrap();
    client
        .initialize(Some("file:///D:/wtd/wtd"), TIMEOUT)
        .expect("initialize");
    client.shutdown();
    assert!(client.exited() || client.has_exited());

    // A further request must error promptly — never block forever.
    let started = Instant::now();
    let result = client.request(
        "textDocument/hover",
        json!({"position": {"line": 0, "character": 0}}),
        Duration::from_millis(500),
        None,
    );
    let elapsed = started.elapsed();
    assert!(result.is_err(), "expected error after shutdown: {result:?}");
    assert!(elapsed < Duration::from_secs(5), "request hung: {elapsed:?}");
}

#[test]
fn p4s3_crash_marks_degraded_and_explicit_restart_recovers() {
    let (manager, _ws, rx) = started_manager("crash");
    assert_eq!(manager.status()["state"], json!("ready"));

    manager.kill_sidecar();

    // The exit sink pushes degraded; status() reconciles on next call.
    wait_event(
        &rx,
        |(e, p)| e == "lsp://status" && p["state"] == json!("degraded"),
        "degraded status event",
    );
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if manager.status()["state"] == json!("degraded") {
            break;
        }
        assert!(Instant::now() < deadline, "status never degraded");
        std::thread::sleep(Duration::from_millis(50));
    }

    // Commands are refused while degraded.
    assert!(manager.symbols("doc.sha").is_err());

    // Explicit restart is the only recovery path.
    let ws2 = temp_dir("crash_restart");
    let result = manager
        .start(ws2.to_str().unwrap(), None, &repo_root(), None)
        .expect("explicit restart must recover");
    assert_eq!(result["state"], json!("ready"), "{result}");
    assert_eq!(manager.status()["state"], json!("ready"));
    manager.stop().unwrap();
}

// ── 1.3/1.4 security ──────────────────────────────────────────────────────

#[test]
fn p4s3_uri_outside_workspace_rejected() {
    let (manager, ws, _rx) = started_manager("security");
    write_file(&ws.join("ok.sha"), CLEAN_SRC);
    manager.did_open("ok.sha", CLEAN_SRC).unwrap();

    for bad in [
        "../escape.sha",
        "..\\escape.sha",
        "sub/../../escape.sha",
        "file:///C:/Windows/evil.sha",
        "C:/Windows/evil.sha",
        "file:///D:/outside.sha",
    ] {
        let err = manager
            .did_open(bad, CLEAN_SRC)
            .expect_err(&format!("{bad} must be rejected"));
        assert!(
            err.contains("خارج") || err.contains("الخروج"),
            "{bad} → unexpected error: {err}"
        );
    }

    // Absolute path INSIDE the workspace is accepted.
    let inside = ws.join("ok.sha");
    manager.did_open(inside.to_str().unwrap(), CLEAN_SRC).unwrap();
    // file:// URI inside the workspace is accepted.
    let uri = format!("file:///{}", inside.to_string_lossy().replace('\\', "/"));
    manager.did_open(&uri, CLEAN_SRC).unwrap();
    manager.stop().unwrap();
}

#[test]
fn p4s3_no_shell_interpolation() {
    // Static: the spawn path is Command::new(exe) with an argv vector —
    // no shell anywhere in lsp_client.rs.
    let src = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lsp_client.rs"),
    )
    .unwrap();
    assert!(src.contains("Command::new(exe)"), "direct exec required");
    for banned in ["cmd /c", "cmd.exe /c", "sh -c", "powershell", "bash -c", "ComSpec"] {
        assert!(!src.contains(banned), "shell interpolation found: {banned}");
    }

    // Dynamic: a path with spaces/metacharacters resolves explicitly and is
    // handed to CreateProcess directly — a spawn attempt fails as an OS
    // exec error, never a shell parse error.
    let weird = temp_dir("weird path & chars!");
    let exe = weird.join("shahin-lsp sidecar.exe");
    write_file(&exe, "not an executable");
    let r = resolve_sidecar(Some(exe.as_os_str()), &repo_root(), None).unwrap();
    assert_eq!(r.path, exe);
    let sink: NotifySink = Arc::new(|_, _| {});
    let err = LspClient::spawn(&r.path, sink, Arc::new(|| {}))
        .err()
        .expect("a text file must not exec");
    assert!(!err.to_string().is_empty(), "spawn error must be reported");
}

// ── 1.2 stale-response cancellation (deterministic via explicit tag) ──────

#[test]
fn p4s3_stale_response_dropped_fresh_delivered() {
    let exe = debug_sidecar();
    let sink: NotifySink = Arc::new(|_, _| {});
    let client = Arc::new(
        LspClient::spawn(&exe, sink, Arc::new(|| {})).unwrap(),
    );
    client.initialize(Some("file:///D:/wtd/wtd"), TIMEOUT).unwrap();

    let uri = "file:///stale_test.sha";
    client.did_open(uri, CLEAN_SRC).unwrap(); // version 1
    client.did_change(uri, CLEAN_SRC).unwrap(); // version 2

    // Tag with the OLD version → response must be dropped as stale.
    let stale = client.request(
        "textDocument/documentSymbol",
        json!({}),
        TIMEOUT,
        Some((uri.to_string(), 1)),
    );
    assert_eq!(
        stale.as_ref().err().map(|e| e.as_str()),
        Some("stale_response"),
        "stale response must not be delivered: {stale:?}"
    );

    // Tag with the live version → delivered normally. documentSymbol needs
    // the textDocument param the manager would inject.
    let fresh = client.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
        TIMEOUT,
        Some((uri.to_string(), 2)),
    );
    assert!(fresh.is_ok(), "fresh response must be delivered: {fresh:?}");

    client.shutdown();
}

// ── hostile-peer controls via the mock sidecar ────────────────────────────

#[test]
fn p4s3_malformed_frames_never_kill_reader_valid_still_delivered() {
    let mock = mock_sidecar();
    let (sink, rx) = event_channel();
    let manager = LspManager::new(sink);
    let ws = temp_dir("mock_frames");

    let result = manager
        .start(ws.to_str().unwrap(), Some(mock.as_os_str()), &repo_root(), None)
        .expect("mock initialize must succeed past the garbage frames");
    // The reader skipped: non-JSON body, garbage header — and still routed
    // the valid id=1 response to the pending initialize request. The mock
    // nests its answer one level deep, mirroring the real server's
    // `result.capabilities` shape.
    assert_eq!(
        result["capabilities"]["capabilities"]["mocked"],
        json!(true),
        "{result}"
    );
    assert_eq!(result["state"], json!("ready"));

    // stderr lines reached the log sink.
    let mut saw_marker = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !saw_marker {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((event, payload)) => {
                if event == "lsp://log"
                    && payload["line"]
                        .as_str()
                        .is_some_and(|l| l.contains("mock-stderr-marker"))
                {
                    saw_marker = true;
                }
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    assert!(saw_marker, "stderr lines never reached lsp://log");
    manager.stop().unwrap();
}

// ── request surface smoke (commands exist and route) ─────────────────────

const PROG_SRC: &str =
    "دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    ارجع أ + ب\n}\nمتغير نتيجة = جمع(1, 2)\n";

#[test]
fn p4s3_doc_requests_route_and_return_lsp_payloads() {
    let (manager, ws, _rx) = started_manager("requests");
    let file = ws.join("prog.sha");
    write_file(&file, PROG_SRC);
    manager.did_open("prog.sha", PROG_SRC).unwrap();

    // Position inside the `جمع` call — every advertised request must reach
    // the server and come back. A JSON-RPC error from the server is a valid
    // LSP answer; only transport failures (timeout/eof/stale/write) fail.
    let pos = json!({ "line": 4, "character": 15 });
    let transport_err = |e: &String| {
        ["timed out", "eof", "stale_response", "write failed", "degraded", "not started"]
            .iter()
            .any(|t| e.contains(t))
    };
    for (name, result) in [
        ("hover", manager.hover("prog.sha", pos.clone())),
        ("definition", manager.definition("prog.sha", pos.clone())),
        ("completion", manager.completion("prog.sha", pos.clone())),
        ("symbols", manager.symbols("prog.sha")),
        ("references", manager.references("prog.sha", pos.clone())),
        ("prepare_rename", manager.prepare_rename("prog.sha", pos.clone())),
        ("rename", manager.rename("prog.sha", pos, "مجموع")),
    ] {
        match result {
            Ok(_) => {}
            Err(e) => assert!(!transport_err(&e), "{name} transport failure: {e}"),
        }
    }
    manager.stop().unwrap();
}

#[test]
fn p4s6_prepare_rename_routes_and_returns_payload() {
    let (manager, ws, _rx) = started_manager("prepare");
    let file = ws.join("prog.sha");
    write_file(&file, PROG_SRC);
    manager.did_open("prog.sha", PROG_SRC).unwrap();

    // Cursor inside the `جمع` call — prepareRename must return the
    // server's range payload (or null), never a transport error.
    let pos = json!({ "line": 4, "character": 15 });
    let result = manager
        .prepare_rename("prog.sha", pos)
        .expect("prepare_rename transport");
    assert!(
        result.is_object() || result.is_null(),
        "prepareRename payload must be a range object or null: {result}"
    );

    // Same containment rule as every document command.
    let err = manager
        .prepare_rename("../escape.sha", json!({ "line": 0, "character": 0 }))
        .expect_err("outside-workspace URI must be rejected");
    assert!(
        err.contains("خارج") || err.contains("الخروج") || err.contains("workspace"),
        "{err}"
    );
    manager.stop().unwrap();
}

// ── P4/S7 (M5/G7): kill → degraded → restart → diagnostics resume ────────

#[test]
fn p4s7_kill_sidecar_degraded_restart_resumes_diagnostics() {
    let (manager, ws, rx) = started_manager("s7recovery");
    let file = ws.join("doc.sha");
    write_file(&file, BAD_SRC);
    manager.did_open("doc.sha", BAD_SRC).unwrap();

    // Baseline: the bad doc publishes E-UNKNOWN-NAME before the kill.
    wait_event(
        &rx,
        |(e, p)| {
            e == "lsp://diagnostics"
                && p["uri"].as_str().is_some_and(|u| u.ends_with("doc.sha"))
                && p["diagnostics"]
                    .as_array()
                    .is_some_and(|d| d.iter().any(|x| x["code"] == json!("E-UNKNOWN-NAME")))
        },
        "baseline publishDiagnostics",
    );

    // Kill the sidecar mid-session → degraded.
    manager.kill_sidecar();
    wait_event(
        &rx,
        |(e, p)| e == "lsp://status" && p["state"] == json!("degraded"),
        "degraded status event after kill",
    );
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if manager.status()["state"] == json!("degraded") {
            break;
        }
        assert!(Instant::now() < deadline, "status never degraded");
        std::thread::sleep(Duration::from_millis(50));
    }

    // Recovery: the frontend auto-restart calls lsp_start; here the manager
    // path is exercised directly (the session-level auto-retry is covered by
    // lsp-session.test.mjs controls).
    let result = manager
        .start(ws.to_str().unwrap(), None, &repo_root(), None)
        .expect("restart after kill must succeed");
    assert_eq!(result["state"], json!("ready"), "{result}");

    // Re-open the same document → a FRESH publishDiagnostics must arrive
    // (the restarted sidecar has no memory of the first session).
    manager.did_open("doc.sha", BAD_SRC).unwrap();
    let (event, params) = wait_event(
        &rx,
        |(e, p)| {
            e == "lsp://diagnostics"
                && p["uri"].as_str().is_some_and(|u| u.ends_with("doc.sha"))
                && p["diagnostics"]
                    .as_array()
                    .is_some_and(|d| d.iter().any(|x| x["code"] == json!("E-UNKNOWN-NAME")))
        },
        "post-recovery publishDiagnostics",
    );
    assert_eq!(event, "lsp://diagnostics");
    assert!(params["diagnostics"].as_array().unwrap().len() >= 1);

    manager.stop().unwrap();
}

// ── P4/S8 — M6 packaging: version handshake + bundling controls ──────────

#[test]
fn p4s8_shahin_version_flag_prints_semver() {
    let exe = repo_root().join("target/debug/shahin.exe");
    assert!(exe.is_file(), "debug shahin binary missing: {exe:?}");
    let out = Command::new(&exe)
        .arg("--version")
        .output()
        .expect("shahin --version must run");
    assert!(out.status.success(), "shahin --version exit: {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    // The handshake extracts a \d+.\d+.\d+ semver from this line.
    assert!(
        text.split_whitespace().any(|t| {
            let mut parts = t.split('.');
            matches!(
                (parts.next(), parts.next(), parts.next(), parts.next()),
                (Some(a), Some(b), Some(c), None)
                    if a.bytes().all(|b| b.is_ascii_digit())
                        && b.bytes().all(|b| b.is_ascii_digit())
                        && c.bytes().all(|b| b.is_ascii_digit())
            )
        }),
        "no semver token in shahin --version output: {text:?}"
    );
}

#[test]
fn p4s8_lsp_version_flag_exits_cleanly() {
    let exe = debug_sidecar();
    assert!(exe.is_file(), "debug shahin-lsp missing: {exe:?}");
    let out = Command::new(&exe)
        .arg("--version")
        .output()
        .expect("shahin-lsp --version must run");
    assert!(
        out.status.success(),
        "shahin-lsp --version must exit promptly: {:?}",
        out.status
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.trim().is_empty(), "empty --version output");
}

#[test]
fn p4s8_handshake_match_via_explicit_mock_allows_start() {
    // Mock reports serverInfo.version="1.2.3"; staged sibling shahin.exe
    // prints "shahin 1.2.3" → the pair verifies and the session reaches
    // `ready`. Every started_manager() call exercises the same path on
    // the real binaries; this pins the explicit-override route.
    let mock = mock_sidecar();
    let (sink, _rx) = event_channel();
    let manager = LspManager::new(sink);
    let ws = temp_dir("s8_match");
    let result = manager
        .start(
            ws.to_str().unwrap(),
            Some(mock.as_os_str()),
            &repo_root(),
            None,
        )
        .expect("matching version pair must start");
    assert_eq!(result["state"], json!("ready"), "{result}");
    manager.stop().unwrap();
}

#[test]
fn p4s8_handshake_mismatch_is_refused_fail_closed() {
    // serverInfo.version="9.9.9" vs fake compiler "shahin 1.2.3".
    let mock = mock_sidecar_versioned("mismatch", "9.9.9", true);
    let (sink, _rx) = event_channel();
    let manager = LspManager::new(sink);
    let ws = temp_dir("s8_mismatch");
    let err = manager
        .start(
            ws.to_str().unwrap(),
            Some(mock.as_os_str()),
            &repo_root(),
            None,
        )
        .expect_err("mismatched version pair must be refused");
    let msg = err.to_string();
    assert!(
        msg.contains("version") || msg.contains("mismatch") || msg.contains("handshake"),
        "refusal must name the version handshake: {msg}"
    );
    assert_eq!(manager.status()["state"], json!("degraded"), "{msg}");
}

#[test]
fn p4s8_handshake_missing_compiler_is_refused_fail_closed() {
    // serverInfo present but no shahin.exe sibling → cannot verify → refuse.
    let mock = mock_sidecar_versioned("nocompiler", "1.2.3", false);
    let (sink, _rx) = event_channel();
    let manager = LspManager::new(sink);
    let ws = temp_dir("s8_nocompiler");
    let err = manager
        .start(
            ws.to_str().unwrap(),
            Some(mock.as_os_str()),
            &repo_root(),
            None,
        )
        .expect_err("unverifiable pair must be refused");
    let msg = err.to_string();
    assert!(
        msg.contains("not found")
            || msg.contains("cannot verify")
            || msg.contains("handshake")
            || msg.contains("shahin"),
        "refusal must explain the missing compiler: {msg}"
    );
    assert_eq!(manager.status()["state"], json!("degraded"), "{msg}");
}

#[test]
fn p4s8_bundled_sidecar_resolves_when_no_build_tree() {
    // A packaged install has no target/{debug,release}: resolution must
    // fall through to the bundled binary.
    let fake_root = temp_dir("s8_pkgroot");
    let bundled = fake_root.join("bundled").join("shahin-lsp-x86_64-pc-windows-msvc.exe");
    fs::create_dir_all(bundled.parent().unwrap()).unwrap();
    fs::write(&bundled, b"fake").unwrap();
    let r = resolve_sidecar(None, &fake_root, Some(&bundled)).unwrap();
    assert_eq!(r.source, SidecarSource::Bundled, "{r:?}");
    assert_eq!(r.path, bundled);

    // Explicit override still wins over bundled.
    let explicit = debug_sidecar();
    let r2 = resolve_sidecar(Some(explicit.as_os_str()), &fake_root, Some(&bundled)).unwrap();
    assert_eq!(r2.source, SidecarSource::Explicit);

    // No bundled either → the honest error.
    let err = resolve_sidecar(None, &fake_root, None).unwrap_err();
    assert!(err.to_string().contains("not found"), "{err}");
}
