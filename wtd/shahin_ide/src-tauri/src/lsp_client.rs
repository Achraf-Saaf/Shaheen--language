//! P4/S3 — M2 IDE transport: a supervised stdio client for `shahin-lsp`.
//!
//! Frozen contract: docs/compiler/AO-P4-S3-IDE-TRANSPORT-PREREG-01.md.
//! Pure Rust — no Tauri types — so every behaviour is testable without a
//! runtime; the command layer in `lib.rs` is a thin wrapper.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// ── 1.1 sidecar resolution ────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidecarSource {
    Explicit,
    TargetDebug,
    TargetRelease,
    Bundled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarResolution {
    pub path: PathBuf,
    pub source: SidecarSource,
}

/// Resolution order (prereg §1.1): explicit override → target/debug →
/// target/release → bundled. An explicit override that does not name an
/// existing file is a hard error — never a silent fallback.
pub fn resolve_sidecar(
    explicit: Option<&OsStr>,
    compiler_root: &Path,
    bundled: Option<&Path>,
) -> Result<SidecarResolution, String> {
    if let Some(raw) = explicit {
        let path = PathBuf::from(raw);
        if path.is_file() {
            return Ok(SidecarResolution {
                path,
                source: SidecarSource::Explicit,
            });
        }
        return Err(format!(
            "SHAHIN_LSP_BIN points at a missing file: {}",
            path.display()
        ));
    }

    for (rel, source) in [
        ("target/debug/shahin-lsp.exe", SidecarSource::TargetDebug),
        ("target/release/shahin-lsp.exe", SidecarSource::TargetRelease),
    ] {
        let candidate = compiler_root.join(rel);
        if candidate.is_file() {
            return Ok(SidecarResolution {
                path: candidate,
                source,
            });
        }
    }

    if let Some(path) = bundled {
        if path.is_file() {
            return Ok(SidecarResolution {
                path: path.to_path_buf(),
                source: SidecarSource::Bundled,
            });
        }
    }

    Err(
        "shahin-lsp sidecar not found: set SHAHIN_LSP_BIN, build the compiler, \
         or bundle the sidecar"
            .to_string(),
    )
}

/// P4/S8 (M6): version handshake — refuse a mismatched sidecar/compiler
/// pair. The compiler binary is the `shahin` sibling of the resolved
/// sidecar; its `--version` output must equal the sidecar's LSP
/// `serverInfo.version`. Fail-closed on every unverifiable step.
fn verify_version_pair(sidecar: &Path, init_result: &Value) -> Result<(), String> {
    let sidecar_version = init_result
        .get("serverInfo")
        .and_then(|s| s.get("version"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "sidecar initialize result carries no serverInfo.version".to_string())?;

    let dir = sidecar.parent().unwrap_or_else(|| Path::new("."));
    let compiler = dir.join(format!("shahin{}", std::env::consts::EXE_SUFFIX));
    if !compiler.is_file() {
        return Err(format!(
            "shahin compiler binary not found next to sidecar ({}): cannot verify the version pair",
            compiler.display()
        ));
    }
    let out = Command::new(&compiler)
        .arg("--version")
        .output()
        .map_err(|e| format!("تعذر تشغيل {} --version: {e}", compiler.display()))?;
    if !out.status.success() {
        return Err(format!("{} --version exited {}", compiler.display(), out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let compiler_version = text
        .split_whitespace()
        .find(|t| {
            let parts: Vec<&str> = t.split('.').collect();
            parts.len() == 3
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        })
        .ok_or_else(|| {
            format!(
                "{} --version output has no semver: {:?}",
                compiler.display(),
                text
            )
        })?;
    if compiler_version != sidecar_version {
        return Err(format!(
            "version mismatch: sidecar reports {sidecar_version}, compiler reports {compiler_version} — refusing the pair"
        ));
    }
    Ok(())
}

// ── wire framing ──────────────────────────────────────────────────────────

enum Frame {
    /// Header terminator not yet buffered — keep reading.
    NeedMore,
    /// Header present but unparseable — drop through the terminator.
    Malformed,
    /// One complete JSON body.
    Body(String),
}

fn take_frame(buf: &mut Vec<u8>) -> Frame {
    let text = String::from_utf8_lossy(buf);
    let Some(header_end) = text.find("\r\n\r\n") else {
        return Frame::NeedMore;
    };
    let header = &text[..header_end];
    let len = header
        .lines()
        .find_map(|l| l.trim().strip_prefix("Content-Length:"))
        .and_then(|v| v.trim().parse::<usize>().ok());
    let Some(len) = len else {
        // Malformed header: discard through the terminator, keep reading.
        buf.drain(..header_end + 4);
        return Frame::Malformed;
    };
    let total = header_end + 4 + len;
    if buf.len() < total {
        return Frame::NeedMore;
    }
    let body = String::from_utf8_lossy(&buf[header_end + 4..total]).into_owned();
    buf.drain(..total);
    Frame::Body(body)
}

fn outbound_frame(body: &str) -> Vec<u8> {
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

// ── client ────────────────────────────────────────────────────────────────

pub type NotifySink = Arc<dyn Fn(&str, Value) + Send + Sync>;
pub type ExitSink = Arc<dyn Fn() + Send + Sync>;

struct Pending {
    /// `(uri, version)` captured at send time for stale cancellation.
    tag: Option<(String, u64)>,
    tx: Sender<Result<Value, String>>,
}

enum Incoming {
    Response { id: u64, result: Result<Value, String> },
    Notification { method: String, params: Value },
}

/// A supervised `shahin-lsp` stdio child. Blocking waits happen on caller
/// threads via bounded channels — nothing here sleeps unbounded.
pub struct LspClient {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    pending: Arc<Mutex<HashMap<u64, Pending>>>,
    doc_versions: Arc<Mutex<HashMap<String, u64>>>,
    next_id: AtomicU64,
    exited: Arc<AtomicBool>,
    /// Set by `shutdown()` so the intentional-exit path does not report
    /// `degraded` through the exit sink.
    expect_exit: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
}

impl LspClient {
    /// Spawn `exe` and start the framing reader. `on_notification` receives
    /// `(method, params)` for every server notification plus `_stderr`
    /// lines; `on_exit` fires once when the reader sees EOF.
    pub fn spawn(
        exe: &Path,
        on_notification: NotifySink,
        on_exit: ExitSink,
    ) -> std::io::Result<Self> {
        // argv vector only — never a shell (prereg §1.4).
        let mut child = Command::new(exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");

        let pending: Arc<Mutex<HashMap<u64, Pending>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let doc_versions: Arc<Mutex<HashMap<String, u64>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let exited = Arc::new(AtomicBool::new(false));
        let expect_exit = Arc::new(AtomicBool::new(false));

        // stdout framing thread: parse Content-Length frames, route
        // responses to their pending oneshot, notifications to the sink.
        let reader_handle = {
            let pending_r = Arc::clone(&pending);
            let doc_versions_r = Arc::clone(&doc_versions);
            let on_notification_r = Arc::clone(&on_notification);
            let on_exit_r = Arc::clone(&on_exit);
            let exited_r = Arc::clone(&exited);
            let expect_exit_r = Arc::clone(&expect_exit);
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut buf: Vec<u8> = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                    loop {
                        match take_frame(&mut buf) {
                            Frame::NeedMore => break,
                            Frame::Malformed => continue,
                            Frame::Body(body) => {
                                let Ok(v) = serde_json::from_str::<Value>(&body)
                                else {
                                    continue;
                                };
                                match classify(v) {
                                    Incoming::Response { id, result } => {
                                        let entry =
                                            pending_r.lock().unwrap().remove(&id);
                                        if let Some(p) = entry {
                                            // Stale-request cancellation:
                                            // drop responses tagged with a
                                            // document version older than
                                            // the live one (prereg §1.2).
                                            let stale = p.tag.as_ref().is_some_and(
                                                |(uri, v)| {
                                                    doc_versions_r
                                                        .lock()
                                                        .unwrap()
                                                        .get(uri)
                                                        .is_some_and(|live| {
                                                            live > v
                                                        })
                                                },
                                            );
                                            let _ = p.tx.send(if stale {
                                                Err("stale_response".to_string())
                                            } else {
                                                result
                                            });
                                        }
                                    }
                                    Incoming::Notification { method, params } => {
                                        on_notification_r(&method, params);
                                    }
                                }
                            }
                        }
                    }
                }
                // EOF: fail every pending request exactly once, flag exit,
                // then notify — unless this was an intentional shutdown.
                let drained: Vec<Pending> = pending_r
                    .lock()
                    .unwrap()
                    .drain()
                    .map(|(_, p)| p)
                    .collect();
                for p in drained {
                    let _ = p.tx.send(Err("eof".to_string()));
                }
                exited_r.store(true, Ordering::SeqCst);
                if !expect_exit_r.load(Ordering::SeqCst) {
                    on_exit_r();
                }
            })
        };

        // stderr capture thread → "_stderr" pseudo-notifications on the log
        // sink (prereg §1.3 `lsp://log`).
        let stderr_reader = {
            let on_notification_s = Arc::clone(&on_notification);
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let trimmed =
                                line.trim_end_matches(['\r', '\n']).to_string();
                            if !trimmed.is_empty() {
                                on_notification_s(
                                    "_stderr",
                                    json!({ "line": trimmed }),
                                );
                            }
                        }
                    }
                }
            })
        };

        Ok(Self {
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            pending,
            doc_versions,
            next_id: AtomicU64::new(1),
            exited,
            expect_exit,
            reader: Some(reader_handle),
            stderr_reader: Some(stderr_reader),
        })
    }

    fn send_frame(&self, body: &str) -> Result<(), String> {
        let mut stdin = self.stdin.lock().unwrap();
        stdin
            .write_all(&outbound_frame(body))
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("lsp write failed: {e}"))
    }

    /// Fire-and-forget notification.
    pub fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.send_frame(&rpc_body(None, method, params))
    }

    /// Request with timeout; `doc_tag` is `(uri, version)` for stale
    /// cancellation, `None` for session-level requests.
    pub fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        doc_tag: Option<(String, u64)>,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel::<Result<Value, String>>();
        self.pending.lock().unwrap().insert(
            id,
            Pending {
                tag: doc_tag,
                tx,
            },
        );
        if let Err(e) = self.send_frame(&rpc_body(Some(id), method, params)) {
            self.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        match rx.recv_timeout(timeout) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(e),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(format!("lsp request {method} timed out"))
            }
        }
    }

    // ── document versions (stale-cancellation tags) ──────────────────────

    pub fn doc_version(&self, uri: &str) -> u64 {
        *self.doc_versions.lock().unwrap().get(uri).unwrap_or(&0)
    }

    fn bump_version(&self, uri: &str) -> u64 {
        let mut map = self.doc_versions.lock().unwrap();
        let e = map.entry(uri.to_string()).or_insert(0);
        *e += 1;
        *e
    }

    pub fn did_open(&self, uri: &str, text: &str) -> Result<(), String> {
        let v = self.bump_version(uri);
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri, "languageId": "shahin",
                    "version": v, "text": text
                }
            }),
        )
    }

    pub fn did_change(&self, uri: &str, text: &str) -> Result<(), String> {
        let v = self.bump_version(uri);
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": v },
                "contentChanges": [{ "text": text }]
            }),
        )
    }

    pub fn did_close(&self, uri: &str) -> Result<(), String> {
        self.doc_versions.lock().unwrap().remove(uri);
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        )
    }

    /// Convenience: doc-scoped request tagged with the live version.
    pub fn request_for_doc(
        &self,
        uri: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let v = self.doc_version(uri);
        self.request(method, params, timeout, Some((uri.to_string(), v)))
    }

    /// `initialize` handshake. Returns the server `result` (capabilities).
    pub fn initialize(
        &self,
        root_uri: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, String> {
        let result = self.request(
            "initialize",
            json!({
                "processId": null,
                "rootUri": root_uri,
                "capabilities": {}
            }),
            timeout,
            None,
        )?;
        let _ = self.notify("initialized", json!({}));
        Ok(result)
    }

    /// Graceful shutdown: request `shutdown`, send `exit`, wait briefly,
    /// then kill the tree. Idempotent; marks `expect_exit` first so the
    /// reader's EOF does not report a spurious `degraded`.
    pub fn shutdown(&self) {
        self.expect_exit.store(true, Ordering::SeqCst);
        let _ = self.request("shutdown", Value::Null, Duration::from_secs(3), None);
        let _ = self.notify("exit", Value::Null);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            {
                let mut child = self.child.lock().unwrap();
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => return,
                    Ok(None) => {}
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.kill_tree();
    }

    /// Kill the whole process tree (prereg §1.2): `taskkill /T /F` on
    /// Windows so no grandchild survives; plain kill elsewhere.
    pub fn kill_tree(&self) {
        let pid = self.child.lock().unwrap().id();
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(windows))]
        {
            let _ = self.child.lock().unwrap().kill();
        }
        let _ = self.child.lock().unwrap().wait();
    }

    /// Whether the reader saw EOF (authoritative liveness signal).
    pub fn exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }

    /// Best-effort non-blocking liveness check.
    pub fn has_exited(&self) -> bool {
        self.child
            .lock()
            .unwrap()
            .try_wait()
            .map(|s| s.is_some())
            .unwrap_or(true)
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        self.expect_exit.store(true, Ordering::SeqCst);
        self.kill_tree();
        // The reader/stderr threads end on their own once the pipes close;
        // join briefly without blocking shutdown paths.
        for h in [self.reader.take(), self.stderr_reader.take()]
            .into_iter()
            .flatten()
        {
            let _ = h.join();
        }
    }
}

/// JSON-RPC body; `params` is omitted entirely when null (some servers
/// reject an explicit `"params": null`).
fn rpc_body(id: Option<u64>, method: &str, params: Value) -> String {
    let mut obj = json!({ "jsonrpc": "2.0", "method": method });
    if let Some(id) = id {
        obj["id"] = json!(id);
    }
    if !params.is_null() {
        obj["params"] = params;
    }
    obj.to_string()
}

fn classify(v: Value) -> Incoming {
    if let Some(id) = v.get("id").and_then(|i| i.as_u64()) {
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("lsp error")
                .to_string();
            return Incoming::Response {
                id,
                result: Err(msg),
            };
        }
        // A server→client request (id + method) gets no response here —
        // shahin-lsp sends none per the frozen S1 contract; it is surfaced
        // as a notification so it is never silently lost.
        if v.get("method").is_some() {
            return Incoming::Notification {
                method: "_server_request".to_string(),
                params: v,
            };
        }
        return Incoming::Response {
            id,
            result: Ok(v.get("result").cloned().unwrap_or(Value::Null)),
        };
    }
    if let Some(method) = v.get("method").and_then(|m| m.as_str()) {
        return Incoming::Notification {
            method: method.to_string(),
            params: v.get("params").cloned().unwrap_or(Value::Null),
        };
    }
    Incoming::Notification {
        method: "_unmatched".to_string(),
        params: v,
    }
}

// ── manager (workspace + status + event sink) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LspStatus {
    Stopped,
    Starting,
    Ready,
    Degraded,
}

impl LspStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Degraded => "degraded",
        }
    }
}

/// URI/path → absolute path confined to `workspace`. Accepts `file://`
/// URIs and workspace-relative paths; rejects `..`, absolute-outside, and
/// symlink escapes (prereg §1.3/§1.4 — same discipline as
/// `resolve_workspace_file` in `lib.rs`).
pub fn uri_to_workspace_path(workspace: &Path, uri_or_path: &str) -> Result<PathBuf, String> {
    let stripped = uri_or_path
        .strip_prefix("file:///")
        .map(|s| s.replace('/', "\\"))
        .or_else(|| {
            uri_or_path
                .strip_prefix("file://")
                .map(|s| s.replace('/', "\\"))
        })
        .unwrap_or_else(|| uri_or_path.to_string());

    let candidate = if Path::new(&stripped).is_absolute() {
        PathBuf::from(&stripped)
    } else {
        workspace.join(&stripped)
    };

    // Lexical containment: any `..` component is rejected outright.
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("مسار الملف يحاول الخروج من مجلد المشروع".to_string());
    }
    let normalized: PathBuf = candidate
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();

    // Canonical containment: resolve what exists; for not-yet-existing
    // files canonicalize the nearest existing ancestor and re-append.
    let resolved = if normalized.exists() {
        normalized.canonicalize().map_err(|e| e.to_string())?
    } else {
        let mut missing: Vec<std::ffi::OsString> = Vec::new();
        let mut cursor = normalized.clone();
        loop {
            if cursor.exists() {
                break;
            }
            match cursor.file_name() {
                Some(name) => {
                    missing.push(name.to_os_string());
                    if !cursor.pop() {
                        return Err("مسار الملف خارج حدود الملف الموجود".to_string());
                    }
                }
                None => return Err("مسار الملف غير صالح".to_string()),
            }
        }
        let mut base = cursor.canonicalize().map_err(|e| e.to_string())?;
        for part in missing.iter().rev() {
            base.push(part);
        }
        base
    };

    if !resolved.starts_with(workspace) {
        return Err("مسار الملف خارج مجلد المشروع".to_string());
    }
    Ok(resolved)
}

fn path_to_file_uri(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/UNC/") {
        format!("file://{rest}")
    } else if let Some(rest) = s.strip_prefix("//?/") {
        format!("file:///{rest}")
    } else {
        format!("file:///{s}")
    }
}

/// Managed LSP session: one sidecar, one workspace, one event sink.
/// All methods are synchronous; commands wrap them in `spawn_blocking`.
pub struct LspManager {
    inner: Mutex<ManagerInner>,
    sink: NotifySink,
    request_timeout: Duration,
}

struct ManagerInner {
    client: Option<Arc<LspClient>>,
    workspace: Option<PathBuf>,
    status: LspStatus,
    last_latency_ms: u64,
}

impl LspManager {
    pub fn new(sink: NotifySink) -> Self {
        Self {
            inner: Mutex::new(ManagerInner {
                client: None,
                workspace: None,
                status: LspStatus::Stopped,
                last_latency_ms: 0,
            }),
            sink,
            request_timeout: Duration::from_secs(10),
        }
    }

    fn emit_status(&self, status: LspStatus, latency_ms: u64) {
        (self.sink)(
            "lsp://status",
            json!({ "state": status.as_str(), "latency_ms": latency_ms }),
        );
    }

    /// Reconcile liveness: a dead child flips the session to `degraded`.
    /// The `degraded` event itself is pushed by the client's exit sink;
    /// this only keeps the stored status truthful for `status()`.
    fn ensure_alive(&self) -> LspStatus {
        let mut inner = self.inner.lock().unwrap();
        if matches!(inner.status, LspStatus::Ready | LspStatus::Starting) {
            if let Some(client) = &inner.client {
                if client.exited() || client.has_exited() {
                    inner.status = LspStatus::Degraded;
                }
            }
        }
        inner.status
    }

    /// `lsp_start`: resolve + spawn + initialize. Explicit restart after
    /// `degraded` is the only recovery path (prereg §1.2).
    pub fn start(
        &self,
        workspace_dir: &str,
        explicit_bin: Option<&OsStr>,
        compiler_root: &Path,
        bundled: Option<&Path>,
    ) -> Result<Value, String> {
        let resolution = resolve_sidecar(explicit_bin, compiler_root, bundled)?;
        let workspace = PathBuf::from(workspace_dir)
            .canonicalize()
            .map_err(|e| format!("تعذر تحديد مجلد العمل: {e}"))?;

        // Sinks wired back into this manager's event channel. The exit
        // hook emits `degraded` directly; `expect_exit` suppresses it for
        // intentional shutdowns.
        let sink_exit = Arc::clone(&self.sink);
        let on_exit: ExitSink = Arc::new(move || {
            sink_exit(
                "lsp://status",
                json!({ "state": "degraded", "latency_ms": 0 }),
            );
        });
        let sink_notif = Arc::clone(&self.sink);
        let on_notification: NotifySink = Arc::new(move |method, params| {
            match method {
                "textDocument/publishDiagnostics" => {
                    sink_notif("lsp://diagnostics", params);
                }
                "_stderr" => {
                    sink_notif("lsp://log", params);
                }
                other => {
                    sink_notif(
                        "lsp://notification",
                        json!({ "method": other, "params": params }),
                    );
                }
            }
        });

        let client = LspClient::spawn(&resolution.path, on_notification, on_exit)
            .map_err(|e| {
                format!(
                    "تعذر تشغيل shahin-lsp ({}): {e}",
                    resolution.path.display()
                )
            })?;
        let client = Arc::new(client);

        {
            let mut inner = self.inner.lock().unwrap();
            // Replace any previous session — its Drop kills the tree.
            inner.client = Some(Arc::clone(&client));
            inner.workspace = Some(workspace.clone());
            inner.status = LspStatus::Starting;
            inner.last_latency_ms = 0;
        }
        self.emit_status(LspStatus::Starting, 0);

        let root_uri = path_to_file_uri(&workspace);
        let started = Instant::now();
        let init = client.initialize(Some(&root_uri), self.request_timeout);
        match init {
            Ok(result) => {
                // P4/S8 (M6): version handshake before declaring ready —
                // a mismatched sidecar/compiler pair is refused fail-closed.
                if let Err(e) = verify_version_pair(&resolution.path, &result) {
                    client.shutdown();
                    let mut inner = self.inner.lock().unwrap();
                    inner.status = LspStatus::Degraded;
                    drop(inner);
                    self.emit_status(LspStatus::Degraded, 0);
                    return Err(format!("lsp version handshake failed: {e}"));
                }
                let latency = started.elapsed().as_millis() as u64;
                let mut inner = self.inner.lock().unwrap();
                inner.status = LspStatus::Ready;
                inner.last_latency_ms = latency;
                drop(inner);
                self.emit_status(LspStatus::Ready, latency);
                Ok(json!({
                    "state": "ready",
                    "capabilities": result,
                    "sidecar": resolution.path.to_string_lossy(),
                    "source": format!("{:?}", resolution.source),
                }))
            }
            Err(e) => {
                let mut inner = self.inner.lock().unwrap();
                inner.status = LspStatus::Degraded;
                drop(inner);
                self.emit_status(LspStatus::Degraded, 0);
                Err(format!("lsp initialize failed: {e}"))
            }
        }
    }

    pub fn stop(&self) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(client) = inner.client.take() {
            client.shutdown();
        }
        inner.status = LspStatus::Stopped;
        inner.workspace = None;
        let latency = inner.last_latency_ms;
        drop(inner);
        self.emit_status(LspStatus::Stopped, latency);
        Ok(())
    }

    /// Kill the sidecar without the graceful handshake — the recovery
    /// path for a wedged session; status reconciles to `degraded`.
    pub fn kill_sidecar(&self) {
        let inner = self.inner.lock().unwrap();
        if let Some(client) = &inner.client {
            client.kill_tree();
        }
    }

    pub fn status(&self) -> Value {
        let status = self.ensure_alive();
        let inner = self.inner.lock().unwrap();
        json!({
            "state": status.as_str(),
            "latency_ms": inner.last_latency_ms,
        })
    }

    /// Run `f` against the live client + workspace without holding the
    /// manager lock across the (bounded) LSP wait.
    fn with_client<T>(
        &self,
        f: impl FnOnce(&LspClient, &Path) -> Result<T, String>,
    ) -> Result<T, String> {
        match self.ensure_alive() {
            LspStatus::Degraded => {
                return Err("lsp session degraded — run lsp_start to restart".into())
            }
            LspStatus::Stopped => {
                return Err("lsp session not started — run lsp_start first".into())
            }
            _ => {}
        }
        let (client, workspace) = {
            let inner = self.inner.lock().unwrap();
            let client = inner
                .client
                .clone()
                .ok_or("lsp session not started — run lsp_start first")?;
            let workspace = inner
                .workspace
                .clone()
                .ok_or("lsp session has no workspace")?;
            (client, workspace)
        };
        f(&client, &workspace)
    }

    fn uri_arg(workspace: &Path, uri_or_path: &str) -> Result<String, String> {
        let path = uri_to_workspace_path(workspace, uri_or_path)?;
        Ok(path_to_file_uri(&path))
    }

    pub fn did_open(&self, uri_or_path: &str, text: &str) -> Result<(), String> {
        self.with_client(|client, workspace| {
            let uri = Self::uri_arg(workspace, uri_or_path)?;
            client.did_open(&uri, text)
        })
    }

    pub fn did_change(&self, uri_or_path: &str, text: &str) -> Result<(), String> {
        self.with_client(|client, workspace| {
            let uri = Self::uri_arg(workspace, uri_or_path)?;
            client.did_change(&uri, text)
        })
    }

    pub fn did_close(&self, uri_or_path: &str) -> Result<(), String> {
        self.with_client(|client, workspace| {
            let uri = Self::uri_arg(workspace, uri_or_path)?;
            client.did_close(&uri)
        })
    }

    fn doc_request(
        &self,
        uri_or_path: &str,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let started = Instant::now();
        let result = self.with_client(|client, workspace| {
            let uri = Self::uri_arg(workspace, uri_or_path)?;
            let params = inject_uri(params, &uri);
            client.request_for_doc(&uri, method, params, self.request_timeout)
        });
        if result.is_ok() {
            let latency = started.elapsed().as_millis() as u64;
            let mut inner = self.inner.lock().unwrap();
            inner.last_latency_ms = latency;
        }
        result
    }

    pub fn completion(&self, uri_or_path: &str, position: Value) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/completion",
            json!({ "position": position }),
        )
    }

    pub fn hover(&self, uri_or_path: &str, position: Value) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/hover",
            json!({ "position": position }),
        )
    }

    pub fn definition(&self, uri_or_path: &str, position: Value) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/definition",
            json!({ "position": position }),
        )
    }

    pub fn references(&self, uri_or_path: &str, position: Value) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/references",
            json!({
                "position": position,
                "context": { "includeDeclaration": true }
            }),
        )
    }

    pub fn prepare_rename(
        &self,
        uri_or_path: &str,
        position: Value,
    ) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/prepareRename",
            json!({ "position": position }),
        )
    }

    pub fn rename(
        &self,
        uri_or_path: &str,
        position: Value,
        new_name: &str,
    ) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/rename",
            json!({ "position": position, "newName": new_name }),
        )
    }

    pub fn symbols(&self, uri_or_path: &str) -> Result<Value, String> {
        self.doc_request(
            uri_or_path,
            "textDocument/documentSymbol",
            json!({}),
        )
    }
}

fn inject_uri(params: Value, uri: &str) -> Value {
    let mut params = params;
    if let Some(obj) = params.as_object_mut() {
        obj.insert("textDocument".to_string(), json!({ "uri": uri }));
    }
    params
}

// ── unit tests (parser-level; process-level controls live in
//    tests/lsp_transport.rs) ───────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_frame_needmore_then_body() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":{}}"#;
        let wire = outbound_frame(body);
        let mut buf = wire[..10].to_vec();
        assert!(matches!(take_frame(&mut buf), Frame::NeedMore));
        buf.extend_from_slice(&wire[10..]);
        match take_frame(&mut buf) {
            Frame::Body(b) => assert_eq!(b, body),
            other => panic!("expected body, got {}", frame_kind(&other)),
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn take_frame_malformed_header_is_dropped_not_fatal() {
        // Garbage header, then a valid frame: the valid body must survive.
        let body = r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#;
        let mut buf = b"this is not a frame\r\n\r\n".to_vec();
        buf.extend_from_slice(&outbound_frame(body));
        assert!(matches!(take_frame(&mut buf), Frame::Malformed));
        match take_frame(&mut buf) {
            Frame::Body(b) => assert_eq!(b, body),
            other => panic!("expected body after malformed, got {}", frame_kind(&other)),
        }
    }

    #[test]
    fn take_frame_non_json_body_is_returned_and_left_to_caller() {
        // Well-formed frame with a non-JSON body: the parser hands the body
        // back; the reader thread skips it via serde parse failure.
        let mut buf = outbound_frame("NOT-JSON");
        match take_frame(&mut buf) {
            Frame::Body(b) => assert_eq!(b, "NOT-JSON"),
            other => panic!("expected body, got {}", frame_kind(&other)),
        }
    }

    fn frame_kind(f: &Frame) -> &'static str {
        match f {
            Frame::NeedMore => "needmore",
            Frame::Malformed => "malformed",
            Frame::Body(_) => "body",
        }
    }

    #[test]
    fn classify_routes_responses_notifications_and_server_requests() {
        match classify(json!({"jsonrpc":"2.0","id":3,"result":{"a":1}})) {
            Incoming::Response { id, result } => {
                assert_eq!(id, 3);
                assert_eq!(result.unwrap()["a"], json!(1));
            }
            other => panic!("expected response, got {}", incoming_kind(&other)),
        }
        match classify(json!({"jsonrpc":"2.0","id":4,"error":{"code":-32601,"message":"no"}})) {
            Incoming::Response { id, result } => {
                assert_eq!(id, 4);
                assert!(result.is_err());
            }
            other => panic!("expected error response, got {}", incoming_kind(&other)),
        }
        match classify(json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":"u"}})) {
            Incoming::Notification { method, params } => {
                assert_eq!(method, "textDocument/publishDiagnostics");
                assert_eq!(params["uri"], json!("u"));
            }
            other => panic!("expected notification, got {}", incoming_kind(&other)),
        }
        // Server→client request (id + method): surfaced, never answered here.
        match classify(json!({"jsonrpc":"2.0","id":9,"method":"workspace/configuration","params":{}})) {
            Incoming::Notification { method, .. } => {
                assert_eq!(method, "_server_request");
            }
            other => panic!("expected server-request notification, got {}", incoming_kind(&other)),
            }
    }

    fn incoming_kind(i: &Incoming) -> &'static str {
        match i {
            Incoming::Response { .. } => "response",
            Incoming::Notification { .. } => "notification",
        }
    }

    #[test]
    fn rpc_body_omits_null_params() {
        let with = rpc_body(Some(1), "m", json!({"a":1}));
        assert!(with.contains("\"params\":{\"a\":1}"), "{with}");
        assert!(with.contains("\"id\":1"), "{with}");
        let without = rpc_body(None, "exit", Value::Null);
        assert!(!without.contains("params"), "{without}");
        assert!(!without.contains("\"id\""), "{without}");
    }
}
