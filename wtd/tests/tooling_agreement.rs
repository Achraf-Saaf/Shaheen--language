//! P4/S2 §1.4 — differential gate: `shahin --check --json` vs LSP
//! `textDocument/didOpen` → `textDocument/publishDiagnostics`.
//!
//! For a frozen corpus the multiset of
//! `(code, severity, range.start.line, range.start.character,
//!   range.end.line, range.end.character)` must agree across the two
//! channels on the default route, and `--check --json` default vs `--arena`
//! must agree on the same corpus. Each entry also pins its expected sorted
//! code list so a classifier regression cannot hide behind channel parity.
//!
//! Frozen contract: docs/compiler/AO-P4-S2-CLI-DIAG-TRUTH-PREREG-01.md.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(30);

// ── frozen corpus ────────────────────────────────────────────────────────

struct Case {
    name: &'static str,
    file: &'static str,
    source: &'static str,
    /// Sorted expected diagnostic codes (empty = clean).
    codes: &'static [&'static str],
}

const CORPUS: &[Case] = &[
    Case {
        name: "valid_main",
        file: "valid_main.sha",
        source: "دالة main() -> عدد {\n    ارجع 0\n}\n",
        codes: &[],
    },
    Case {
        name: "undefined_names",
        file: "undefined_names.sha",
        source: "دالة الرئيسي() {\nاطبع(كلب)\nاطبع(كلب2)\nأرجع 0\n}\n",
        codes: &["E-UNKNOWN-NAME", "E-UNKNOWN-NAME"],
    },
    Case {
        name: "type_mismatch",
        file: "type_mismatch.sha",
        source: "دالة main() -> عدد {\n    متغير س = 5 + \"مرحبا\"\n    ارجع 0\n}\n",
        codes: &["E-TYPE"],
    },
    Case {
        name: "ownership_use_after_move",
        file: "ownership_use_after_move.sha",
        source: "دالة foo() { متغير س = \"نص\"; متغير ص = س; متغير ض = س; }\n",
        codes: &["E-USE-AFTER-MOVE"],
    },
    Case {
 name: "syntax_error",
        file: "syntax_error.sha",
        source: "دالة main( -> عدد {\n",
        codes: &["E10001", "E10001", "E10001"],
    },
    Case {
        name: "multi_error",
        file: "multi_error.sha",
        source: "دالة الرئيسي() {\nاطبع(كلب)\nاطبع(\"مرحبا\")\nاطبع(كلب2)\nاطبع(\"عالم\")\nاطبع(قطة)\nأرجع 0\n}\n",
        codes: &["E-UNKNOWN-NAME", "E-UNKNOWN-NAME", "E-UNKNOWN-NAME"],
    },
    Case {
        name: "imported_file",
        file: "imported_file.sha",
        source: "استورد \"helper\"\nدالة main() -> عدد {\n    معرّفة()\n    ارجع 0\n}\n",
        codes: &["E-UNKNOWN-NAME"],
    },
];

// ── stdio LSP client (same framing as p4_s1 controls) ────────────────────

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
            json!({ "processId": null, "rootUri": null, "capabilities": {} }),
        )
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

// ── key extraction ───────────────────────────────────────────────────────

/// Frozen comparison key (prereg §1.4):
/// `(code, severity, start.line, start.character, end.line, end.character)`.
type Key = (String, i64, i64, i64, i64, i64);

fn severity_number(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or(-1),
        Value::String(s) => match s.as_str() {
            "error" => 1,
            "warning" => 2,
            "info" => 3,
            "hint" => 4,
            other => panic!("unknown severity {other}"),
        },
        _ => panic!("bad severity {v}"),
    }
}

fn check_json_keys(dir: &PathBuf, file: &str, arena: bool) -> Vec<Key> {
    let mut args: Vec<&str> = Vec::new();
    if arena {
        args.push("--arena");
    }
    args.extend(["--check", "--json", file]);
    let out = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(&args)
        .current_dir(dir)
        .output()
        .expect("spawn shahin --check --json");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let start = stdout.find('{').expect("JSON in --check --json stdout");
    let v: Value = serde_json::from_str(&stdout[start..]).expect("parse --check --json");
    let mut keys: Vec<Key> = v["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .map(|d| {
            (
                d["code"].as_str().unwrap_or("").to_string(),
                severity_number(&d["severity"]),
                d["range"]["start"]["line"].as_i64().unwrap(),
                d["range"]["start"]["character"].as_i64().unwrap(),
                d["range"]["end"]["line"].as_i64().unwrap(),
                d["range"]["end"]["character"].as_i64().unwrap(),
            )
        })
        .collect();
    keys.sort();
    keys
}

fn lsp_keys(c: &mut LspClient, uri: &str, text: &str) -> Vec<Key> {
    c.did_open_for_agreement(uri, text);
    let note = c.published_for(uri);
    let mut keys: Vec<Key> = note["params"]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .map(|d| {
            let code = match &d["code"] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            (
                code,
                d["severity"].as_i64().unwrap_or(-1),
                d["range"]["start"]["line"].as_i64().unwrap(),
                d["range"]["start"]["character"].as_i64().unwrap(),
                d["range"]["end"]["line"].as_i64().unwrap(),
                d["range"]["end"]["character"].as_i64().unwrap(),
            )
        })
        .collect();
    keys.sort();
    keys
}

impl LspClient {
    fn did_open_for_agreement(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri, "languageId": "shahin",
                    "version": 1, "text": text
                }
            }),
        );
    }
}

fn uri_for(dir: &std::path::Path, file: &str) -> String {
    let abs = dir.to_string_lossy().replace('\\', "/");
    let abs = format!("{}/{}", abs.trim_end_matches('/'), file);
    format!("file:///{}", abs.trim_start_matches('/'))
}

// ── controls ─────────────────────────────────────────────────────────────

#[test]
fn tooling_agreement_corpus() {
    let dir = std::env::temp_dir().join(format!("p4s2_agreement_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // helper.sha for the imported_file corpus entry (content irrelevant to
    // the lint channel, which analyses the entry file only — kept for
    // realism and future run-path use).
    std::fs::write(
        dir.join("helper.sha"),
        "عام دالة معرّفة() -> عدد {\nاطبع(مجهول)\nأرجع 0\n}\n",
    )
    .unwrap();

    let mut client = LspClient::spawn();
    client.initialize();

    for case in CORPUS {
        let path = dir.join(case.file);
        std::fs::write(&path, case.source).unwrap();

        let cli_keys = check_json_keys(&dir, case.file, false);
        let uri = uri_for(&dir, case.file);
        let lsp = lsp_keys(&mut client, &uri, case.source);

        assert_eq!(
            cli_keys, lsp,
            "channel disagreement on {}\nCLI: {cli_keys:?}\nLSP: {lsp:?}",
            case.name
        );

        let mut codes: Vec<&str> = cli_keys.iter().map(|k| k.0.as_str()).collect();
        codes.sort_unstable();
        assert_eq!(
            codes.as_slice(),
            case.codes,
            "unexpected code multiset on {}",
            case.name
        );

        client.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
    }

    client.shutdown_exit();
}

#[test]
fn tooling_agreement_route_parity() {
    let dir = std::env::temp_dir().join(format!("p4s2_agree_parity_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("helper.sha"), "دالة x() -> عدد { ارجع 0 }\n").unwrap();

    for case in CORPUS {
        let path = dir.join(case.file);
        std::fs::write(&path, case.source).unwrap();
        let default = check_json_keys(&dir, case.file, false);
        let arena = check_json_keys(&dir, case.file, true);
        assert_eq!(
            default, arena,
            "--check --json route disagreement on {}",
            case.name
        );
    }
}
