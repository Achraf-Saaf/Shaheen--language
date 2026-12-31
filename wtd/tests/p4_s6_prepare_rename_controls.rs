//! P4/S6 — prepareRename surface controls.
//!
//! Drives the real `shahin-lsp` sidecar over stdio and pins: (1) the
//! `renameProvider.prepareProvider` capability is honestly advertised,
//! (2) prepareRename returns null on a non-renameable position,
//! (3) prepareRename returns a UTF-16 range on a declared `دالة` name,
//! (4) unadvertised methods still fail `-32601`.
//! Frozen contract: docs/compiler/AO-P4-S6-LSP-SURFACE-1-PREREG-01.md.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(30);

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

    fn send(&mut self, v: &Value) {
        let body = serde_json::to_string(v).unwrap();
        let stdin = self.stdin.as_mut().expect("stdin open");
        let head = format!("Content-Length: {}\r\n\r\n", body.len());
        stdin.write_all(head.as_bytes()).unwrap();
        stdin.write_all(body.as_bytes()).unwrap();
        stdin.flush().unwrap();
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

const SRC: &str = "دالة جمع(أ: عدد, ب: عدد) -> عدد {\n    رجع أ + ب\n}\nمتغير نتيجة = جمع(1, 2)\n";

#[test]
fn p4s6_capability_advertises_prepare_provider() {
    let mut c = LspClient::spawn();
    let init = c.initialize();
    let rename_provider = init
        .pointer("/result/capabilities/renameProvider")
        .unwrap_or_else(|| panic!("renameProvider missing: {init}"));
    assert_eq!(
        rename_provider.get("prepareProvider"),
        Some(&json!(true)),
        "renameProvider must advertise prepareProvider: {rename_provider}"
    );
    c.shutdown_exit();
}

#[test]
fn p4s6_prepare_rename_keyword_returns_null() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s6_kw.sha";
    c.did_open(uri, SRC, 1);
    let _ = c.published_for(uri);
    // `=` operator on line 3 — not inside any identifier token.
    let resp = c.request(10, "textDocument/prepareRename", pos_params(uri, 3, 12));
    assert_eq!(
        resp.get("result"),
        Some(&Value::Null),
        "keyword position must yield null: {resp}"
    );
    c.shutdown_exit();
}

#[test]
fn p4s6_prepare_rename_valid_returns_utf16_range() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s6_ok.sha";
    c.did_open(uri, SRC, 1);
    let _ = c.published_for(uri);
    // `جمع` declaration name on line 0: "دالة جمع(" — د=0..3, space=4,
    // ج=5 ع=6 م=7 → UTF-16 cols 5..8.
    let resp = c.request(11, "textDocument/prepareRename", pos_params(uri, 0, 6));
    let range = resp
        .pointer("/result/start")
        .and_then(|_| resp.pointer("/result"))
        .unwrap_or_else(|| panic!("prepareRename must return a range: {resp}"));
    assert_eq!(
        range.pointer("/start/line"),
        Some(&json!(0)),
        "range: {range}"
    );
    assert_eq!(range.pointer("/start/character"), Some(&json!(5)), "range: {range}");
    assert_eq!(range.pointer("/end/line"), Some(&json!(0)), "range: {range}");
    assert_eq!(range.pointer("/end/character"), Some(&json!(8)), "range: {range}");
    c.shutdown_exit();
}

#[test]
fn p4s6_unadvertised_methods_still_32601() {
    let mut c = LspClient::spawn();
    c.initialize();
    let uri = "file:///p4s6_fmt.sha";
    c.did_open(uri, SRC, 1);
    let _ = c.published_for(uri);
    let resp = c.request(
        12,
        "textDocument/formatting",
        json!({
            "textDocument": { "uri": uri },
            "options": { "tabSize": 4, "insertSpaces": true }
        }),
    );
    assert_eq!(
        resp.pointer("/error/code"),
        Some(&json!(-32601)),
        "formatting must stay unadvertised: {resp}"
    );
    c.shutdown_exit();
}
