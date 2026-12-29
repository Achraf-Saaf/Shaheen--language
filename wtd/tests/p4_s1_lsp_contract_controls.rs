//! P4/S1 — LSP/tooling contract controls.
//!
//! Drives the real `shahin-lsp` sidecar binary over stdio (Content-Length
//! framed JSON-RPC) and the `shahin --check --json` CLI mode. Frozen
//! contract: docs/compiler/AO-P4-S1-LSP-CONTRACT-PREREG-01.md.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(30);

// ── stdio client ─────────────────────────────────────────────────────────

struct LspClient {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Value>,
    _reader: std::thread::JoinHandle<()>,
}

impl LspClient {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_shahin-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn shahin-lsp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut len = None;
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => return,
                        Ok(_) => {
                            let t = line.trim();
                            if t.is_empty() {
                                break;
                            }
                            if let Some(v) = t.strip_prefix("Content-Length:") {
                                len = v.trim().parse::<usize>().ok();
                            }
                        }
                    }
                }
                let Some(n) = len else { return };
                let mut buf = vec![0u8; n];
                if reader.read_exact(&mut buf).is_err() {
                    return;
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                    if tx.send(v).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            child,
            stdin: Some(stdin),
            rx,
            _reader: reader,
        }
    }

    fn send_raw(&mut self, body: &str) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        let head = format!("Content-Length: {}\r\n\r\n", body.len());
        stdin.write_all(head.as_bytes()).unwrap();
        stdin.write_all(body.as_bytes()).unwrap();
        stdin.flush().unwrap();
    }

    fn send(&mut self, v: &Value) {
        self.send_raw(&serde_json::to_string(v).unwrap());
    }

    fn recv_matching(&self, pred: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let msg = self
                .rx
                .recv_timeout(remaining.max(Duration::from_millis(1)))
                .expect("timed out waiting for matching LSP message");
            if pred(&msg) {
                return msg;
            }
        }
    }

    fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(&json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params
        }));
        self.recv_matching(|m| m.get("id") == Some(&json!(id)))
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({
            "jsonrpc": "2.0", "method": method, "params": params
        }));
    }

    fn initialize(&mut self) -> Value {
        self.request(
            1,
            "initialize",
            json!({
                "processId": null,
                "rootUri": null,
                "capabilities": {}
            }),
        )
    }

    fn did_open(&mut self, uri: &str, text: &str, version: i64) {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri, "languageId": "shahin",
                    "version": version, "text": text
                }
            }),
        );
    }

    fn did_change(&mut self, uri: &str, text: &str, version: i64) {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text }]
            }),
        );
    }

    fn did_close(&mut self, uri: &str) {
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
    }

    fn published_for(&self, uri: &str) -> Value {
        self.recv_matching(|m| {
            m.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && m.pointer("/params/uri") == Some(&json!(uri))
        })
    }

    fn shutdown_exit(&mut self) {
        let resp = self.request(900, "shutdown", Value::Null);
        assert_eq!(resp.get("result"), Some(&Value::Null), "shutdown: {resp}");
        self.notify("exit", Value::Null);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    assert!(status.success(), "exit status: {status}");
                    return;
                }
                Ok(None) => {
                    assert!(Instant::now() < deadline, "server did not exit");
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => panic!("wait failed: {e}"),
            }
        }
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn pos_params(uri: &str, line: u64, character: u64) -> Value {
    json!({
        "textDocument": { "uri": uri },
        "position": { "line": line, "character": character }
    })
}

fn utf16_col(line: &str, byte_col: usize) -> u64 {
    line[..byte_col].encode_utf16().count() as u64
}

fn temp_sha(name: &str, content: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("p4s1_{}_{}", std::process::id(), name));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.sha");
    std::fs::write(&path, content).unwrap();
    path
}

fn run_check_json(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(args)
        .output()
        .expect("spawn shahin");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

// ── controls ─────────────────────────────────────────────────────────────

#[test]
fn p4_s1_initialize_capabilities_only_implemented() {
    let mut c = LspClient::spawn();
    let resp = c.initialize();
    let caps = &resp["result"]["capabilities"];
    let s = caps.to_string();
    for banned in [
        "documentFormattingProvider",
        "codeActionProvider",
        "semanticTokensProvider",
        "documentRangeFormattingProvider",
        "workspaceSymbolProvider",
        "executeCommandProvider",
    ] {
        assert!(!s.contains(banned), "capability {banned} must not be advertised: {s}");
    }
    assert!(caps["completionProvider"].is_object());
    assert_eq!(caps["hoverProvider"], json!(true));
    assert_eq!(caps["definitionProvider"], json!(true));
    assert_eq!(caps["referencesProvider"], json!(true));
    // P4/S6: renameProvider is now an options object advertising
    // prepareProvider (prepareRename is implemented + gated).
    assert_eq!(
        caps["renameProvider"]["prepareProvider"],
        json!(true),
        "renameProvider: {caps}"
    );
    assert_eq!(caps["documentSymbolProvider"], json!(true));
    c.shutdown_exit();
}

#[test]
fn p4_s1_didopen_publishes_one_diagnostic() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_err.sha";
    c.did_open(uri, "متغير س = 5 + \"مرحبا\"", 1);
    let note = c.published_for(uri);
    let diags = note["params"]["diagnostics"].as_array().unwrap();
    assert_eq!(diags.len(), 1, "exactly one diagnostic: {diags:?}");
    assert_eq!(diags[0]["code"], json!("E-TYPE"));
    assert_eq!(diags[0]["severity"], json!(1));
    // Expression `5 + "مرحبا"` starts at UTF-16 col 10 on line 0.
    assert_eq!(diags[0]["range"]["start"]["line"], json!(0));
    assert_eq!(diags[0]["range"]["start"]["character"], json!(10));
    c.shutdown_exit();
}

#[test]
fn p4_s1_didopen_valid_publishes_empty() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_ok.sha";
    c.did_open(uri, "متغير س = 5", 1);
    let note = c.published_for(uri);
    assert_eq!(note["params"]["diagnostics"], json!([]));
    c.shutdown_exit();
}

#[test]
fn p4_s1_didchange_clears_stale_diagnostics() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_change.sha";
    c.did_open(uri, "متغير اسم = abc", 1);
    let first = c.published_for(uri);
    assert!(!first["params"]["diagnostics"].as_array().unwrap().is_empty());
    c.did_change(uri, "متغير س = 5", 2);
    let second = c.published_for(uri);
    assert_eq!(second["params"]["diagnostics"], json!([]));
    c.shutdown_exit();
}

#[test]
fn p4_s1_didclose_publishes_empty() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_close.sha";
    c.did_open(uri, "متغير اسم = abc", 1);
    let _ = c.published_for(uri);
    c.did_close(uri);
    let note = c.published_for(uri);
    assert_eq!(note["params"]["diagnostics"], json!([]));
    c.shutdown_exit();
}

#[test]
fn p4_s1_completion_returns_items() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_comp.sha";
    c.did_open(uri, "متغير اسمي = 5\nاطبع(", 1);
    let _ = c.published_for(uri);
    let resp = c.request(
        10,
        "textDocument/completion",
        pos_params(uri, 1, 5),
    );
    let items = resp["result"]["items"].as_array().expect("completion items");
    assert!(!items.is_empty(), "completion must return items: {resp}");
    c.shutdown_exit();
}

#[test]
fn p4_s1_hover_returns_content() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_hover.sha";
    c.did_open(uri, "متغير اسمي = 5\nاطبع(اسمي)", 1);
    let _ = c.published_for(uri);
    let resp = c.request(
        11,
        "textDocument/hover",
        pos_params(uri, 1, 7),
    );
    assert!(
        !resp["result"].is_null(),
        "hover must return content: {resp}"
    );
    c.shutdown_exit();
}

#[test]
fn p4_s1_definition_references_rename_roundtrip() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_nav.sha";
    let src = "دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\nمتغير نتيجة = جمع(1, 2)\n";
    c.did_open(uri, src, 1);
    let _ = c.published_for(uri);

    // definition on the call `جمع` at line 3, col 15 (UTF-16 == chars here)
    let def = c.request(
        20,
        "textDocument/definition",
        pos_params(uri, 3, 15),
    );
    assert!(
        !def["result"].is_null(),
        "definition must resolve the call: {def}"
    );

    let refs = c.request(
        21,
        "textDocument/references",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 5 },
            "context": { "includeDeclaration": true }
        }),
    );
    let locations = refs["result"].as_array().expect("references array");
    assert!(!locations.is_empty(), "references must be non-empty: {refs}");

    let prep = c.request(
        22,
        "textDocument/prepareRename",
        pos_params(uri, 0, 5),
    );
    assert!(!prep["result"].is_null(), "prepareRename: {prep}");
    let ren = c.request(
        23,
        "textDocument/rename",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 5 },
            "newName": "زائد"
        }),
    );
    let changes = ren["result"]["changes"][uri].as_array();
    assert!(
        changes.map(|a| !a.is_empty()).unwrap_or(false),
        "rename must produce edits: {ren}"
    );
    c.shutdown_exit();
}

#[test]
fn p4_s1_document_symbol_utf16_and_normalized() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_sym.sha";
    // `دالة` (taa marbuta) and `داله` (haa) must both appear once; the emoji
    // line forces UTF-16 column math (🚀 = 2 UTF-16 units).
    let src = concat!(
        "دالة أولى() {\n",
        "    رجع 1\n",
        "}\n",
        "متغير قيمة = 42\n",
        "اطبع(\"🚀\")\n",
        "داله ثانية() {\n",
        "    رجع 2\n",
        "}\n",
    );
    c.did_open(uri, src, 1);
    let _ = c.published_for(uri);
    let resp = c.request(
        30,
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
    );
    let symbols = resp["result"].as_array().expect("symbol array");
    let names: Vec<&str> = symbols.iter().map(|s| s["name"].as_str().unwrap()).collect();
    // The lexer folds Arabic (أ→ا, ة→ه, ى→ي), so symbol names are the
    // normalized forms — `دالة`/`داله` both appear exactly once.
    assert_eq!(names, vec!["اولي", "قيمه", "ثانيه"], "symbols: {names:?}");

    let kinds: Vec<&str> = symbols
        .iter()
        .map(|s| {
            let k = s["kind"].as_u64().unwrap();
            match k {
                12 => "function",
                13 => "variable",
                _ => "other",
            }
        })
        .collect();
    assert_eq!(kinds, vec!["function", "variable", "function"]);

    // selection_range of the first function covers exactly the 4-unit name
    // token `أولى` at line 0 (source spelling; the reported name is folded).
    let sel = &symbols[0]["selectionRange"];
    let name = "أولى";
    let line0 = "دالة أولى() {";
    let byte_col = line0.find(name).unwrap();
    let expected_start = utf16_col(line0, byte_col);
    let expected_end = expected_start + name.encode_utf16().count() as u64;
    assert_eq!(sel["start"]["line"], json!(0));
    assert_eq!(sel["start"]["character"], json!(expected_start));
    assert_eq!(sel["end"]["character"], json!(expected_end));
    // No range may use byte lengths: the emoji line must still be consistent.
    for s in symbols {
        let r = &s["range"];
        assert!(r["end"]["line"].as_u64().unwrap() >= r["start"]["line"].as_u64().unwrap());
        assert!(r["end"]["character"].as_u64().unwrap() >= r["start"]["character"].as_u64().unwrap());
    }
    c.shutdown_exit();
}

#[test]
fn p4_s1_unadvertised_methods_fail_closed() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_unadv.sha";
    c.did_open(uri, "متغير س = 5", 1);
    let _ = c.published_for(uri);
    for (i, method) in [
        "textDocument/formatting",
        "textDocument/codeAction",
        "textDocument/semanticTokens/full",
        "workspace/symbol",
        "workspace/executeCommand",
    ]
    .iter()
    .enumerate()
    {
        let resp = c.request(
            40 + i as u64,
            method,
            json!({ "textDocument": { "uri": uri } }),
        );
        assert_eq!(
            resp["error"]["code"],
            json!(-32601),
            "{method} must fail closed: {resp}"
        );
    }
    c.shutdown_exit();
}

#[test]
fn p4_s1_malformed_json_gets_32700_and_server_survives() {
    let mut c = LspClient::spawn();
    c.initialize();
    c.send_raw("this is not json at all");
    let err = c.recv_matching(|m| m.get("error").is_some());
    assert_eq!(err["error"]["code"], json!(-32700), "{err}");
    // Server must still answer a valid request afterwards.
    let uri = "file:///p4s1_after_bad.sha";
    c.did_open(uri, "متغير س = 5", 1);
    let note = c.published_for(uri);
    assert_eq!(note["params"]["diagnostics"], json!([]));
    c.shutdown_exit();
}

#[test]
fn p4_s1_notifications_get_no_response() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_notif.sha";
    c.did_open(uri, "متغير س = 5", 1);
    // The only message produced by didOpen is the publishDiagnostics
    // notification — it must carry no `id` and no `result`.
    let note = c.published_for(uri);
    assert!(note.get("id").is_none(), "notification must have no id: {note}");
    assert!(note.get("result").is_none());
    // No JSON-RPC response may be emitted for the notification: drain the
    // channel briefly and assert no framed message carries an `id` member.
    let drain_deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < drain_deadline {
        match c.rx.recv_timeout(Duration::from_millis(50)) {
            Ok(msg) => assert!(msg.get("id").is_none(), "response to notification: {msg}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    c.shutdown_exit();
}

#[test]
fn p4_s1_shutdown_exit_terminates_cleanly() {
    let mut c = LspClient::spawn();
    c.initialize();
    c.shutdown_exit();
}

#[test]
fn p4_s1_analysis_panic_does_not_kill_server() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s1_panic.sha";
    // Pathological input: deeply nested / malformed-ish but parseable text.
    let nasty = format!("{}", "(".repeat(500));
    c.did_open(uri, &nasty, 1);
    let _ = c.published_for(uri);
    // A follow-up valid request must still be answered.
    let uri2 = "file:///p4s1_after_panic.sha";
    c.did_open(uri2, "متغير س = 5", 1);
    let note = c.published_for(uri2);
    assert_eq!(note["params"]["diagnostics"], json!([]));
    c.shutdown_exit();
}

#[test]
fn p4_s1_check_json_clean_exit0_schema() {
    let f = temp_sha("clean", "متغير س = 5\n");
    let (code, stdout, _stderr) = run_check_json(&["--check", "--json", f.to_str().unwrap()]);
    assert_eq!(code, 0, "clean file must exit 0");
    let v: Value = serde_json::from_str(stdout.trim()).expect("stdout must be JSON");
    assert_eq!(v["version"], json!(1));
    assert_eq!(v["diagnostics"], json!([]));
    assert_eq!(v["summary"]["errors"], json!(0));
    assert!(v["file"].is_string());
}

#[test]
fn p4_s1_check_json_error_exit1_diagnostics() {
    let f = temp_sha("err", "متغير س = 5 + \"مرحبا\"\n");
    let (code, stdout, _stderr) = run_check_json(&["--check", "--json", f.to_str().unwrap()]);
    assert_eq!(code, 1, "error file must exit 1");
    let v: Value = serde_json::from_str(stdout.trim()).expect("stdout must be JSON");
    let diags = v["diagnostics"].as_array().unwrap();
    assert_eq!(diags.len(), 1, "exactly one diagnostic (D1): {diags:?}");
    assert_eq!(diags[0]["code"], json!("E-TYPE"));
    assert_eq!(diags[0]["severity"], json!("error"));
    assert_eq!(diags[0]["range"]["start"]["character"], json!(10));
    assert_eq!(v["summary"]["errors"], json!(1));
}

#[test]
fn p4_s1_check_json_usage_exit2() {
    let (code, stdout, _stderr) = run_check_json(&["--check", "--json"]);
    assert_eq!(code, 2);
    assert!(stdout.trim().is_empty(), "usage error must not print JSON");
    let missing = temp_sha("missing_dir", "").join("nope.sha");
    let (code2, stdout2, _e2) =
        run_check_json(&["--check", "--json", missing.to_str().unwrap()]);
    assert_eq!(code2, 2);
    assert!(stdout2.trim().is_empty());
}

#[test]
fn p4_s1_check_json_route_parity() {
    let f = temp_sha("parity", "متغير اسم = abc\nمتغير س = 5 + \"مرحبا\"\n");
    let path = f.to_str().unwrap();
    let (c1, out1, _) = run_check_json(&["--check", "--json", path]);
    let (c2, out2, _) = run_check_json(&["--check", "--json", "--arena", path]);
    assert_eq!(c1, c2);
    let v1: Value = serde_json::from_str(out1.trim()).unwrap();
    let v2: Value = serde_json::from_str(out2.trim()).unwrap();
    assert_eq!(
        v1["diagnostics"], v2["diagnostics"],
        "Legacy and --arena must produce identical diagnostics"
    );
}

#[test]
fn p4_s1_exit_on_clean_eof() {
    let mut c = LspClient::spawn();
    c.initialize();
    drop(c.stdin.take());
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match c.child.try_wait() {
            Ok(Some(status)) => {
                assert!(status.success());
                return;
            }
            Ok(None) => {
                assert!(Instant::now() < deadline, "server did not exit on EOF");
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => panic!("wait failed: {e}"),
        }
    }
}
