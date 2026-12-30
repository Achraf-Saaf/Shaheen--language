//! P4/S7 — M5 quality/performance/robustness gates.
//!
//! Prereg: docs/compiler/AO-P4-S7-M5-QUALITY-PREREG-01.md (frozen).
//! G1 determinism (100 runs) · G2 robustness corpus · G3/G4/G5 latency
//! budgets at the analysis/symbol layer · G6 sidecar RSS on 10k lines.
//! Recovery (G7) lives in shahin_ide/src-tauri/tests/lsp_transport.rs and
//! shahin_ide/scripts/lsp-session.test.mjs.

use shahin::lsp::analysis::ToolingDiagnostic;
use shahin::lsp::{lint, symbols};
use std::process::{Child, Command, Stdio};
use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

// ── Corpus ─────────────────────────────────────────────────────────────

/// 8-source corpus covering the M5 robustness list plus diagnostic variety.
fn corpus() -> Vec<(&'static str, String)> {
    let big_ok = (0..10_000)
        .map(|i| format!("متغير س{i} = {i}\n"))
        .collect::<String>();
    let mid = (0..500)
        .map(|i| {
            if i % 50 == 25 {
                "متغير خطأ = 5 + \"مرحبا\"\n".to_string()
            } else {
                format!("متغير س{i} = {i}\n")
            }
        })
        .collect::<String>();
    vec![
        ("valid", "داله سلام() -> عدد { ارجع 1 }\n".to_string()),
        ("type_error", "متغير س = 5 + \"مرحبا\"\n".to_string()),
        ("ownership_move", "متغير س = 1\nمتغير ص = س\nارجع س\n".to_string()),
        ("unknown_name", "متغير اسم = abc\n".to_string()),
        ("syntax_error", "متغير س = \n".to_string()),
        ("mixed_arabic_latin", "function foo() { return 1; }\nمتغير س = foo()\n".to_string()),
        ("empty", String::new()),
        ("ten_thousand_lines", big_ok),
        ("mid_typing_unterminated_string", "متغير س = \"مرحبا\nمتغير ص = 2\n".to_string()),
        ("unclosed_comment", "/* هذا تعليق\nمتغير س = 1\n".to_string()),
        ("crlf", "متغير س = 1\r\nمتغير ص = 2\r\n".to_string()),
        ("bom", "\u{feff}متغير س = 1\n".to_string()),
        ("emoji_rtl", "متغير 🚀س = \"مرحبا 👋\"\nارجع س\n".to_string()),
        ("mid_500", mid),
    ]
}

fn fingerprint(diags: &[ToolingDiagnostic]) -> Vec<(String, String, u32, u32, u32, u32, String)> {
    diags
        .iter()
        .map(|d| {
            (
                d.code.clone().unwrap_or_default(),
                format!("{:?}", d.severity),
                d.range.start_line,
                d.range.start_character,
                d.range.end_line,
                d.range.end_character,
                d.message.clone(),
            )
        })
        .collect()
}

fn utf16_line_lens(source: &str) -> Vec<usize> {
    source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).encode_utf16().count())
        .collect()
}

fn percentile(sorted: &mut [u128], p: f64) -> u128 {
    if sorted.is_empty() {
        return 0;
    }
    sorted.sort_unstable();
    let idx = ((sorted.len() as f64 - 1.0) * p).ceil() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

// ── G1: determinism ────────────────────────────────────────────────────

#[test]
fn m5_determinism_100_runs_identical() {
    let cases = corpus();
    for (name, source) in &cases {
        let uri = format!("file:///m5/{name}.sha");
        let baseline = fingerprint(&lint::analyze(source, &uri));
        for run in 0..100 {
            let got = fingerprint(&lint::analyze(source, &uri));
            assert_eq!(
                got, baseline,
                "run {run}: diagnostics drifted for corpus case {name}"
            );
        }
    }
}

// ── G2: robustness corpus ──────────────────────────────────────────────

#[test]
fn m5_robustness_corpus_in_bounds() {
    for (name, source) in &corpus() {
        let uri = format!("file:///m5/{name}.sha");
        // Completing at all is the no-panic assertion; catch_unwind makes a
        // panic an explicit failure with the case name.
        let diags = std::panic::catch_unwind(|| lint::analyze(source, &uri))
            .unwrap_or_else(|_| panic!("lint::analyze panicked on corpus case {name}"));
        let lens = utf16_line_lens(source);
        for d in &diags {
            let r = d.range;
            assert!(
                (r.start_line as usize) < lens.len() && (r.end_line as usize) < lens.len(),
                "{name}: diagnostic line out of bounds: {:?}",
                fingerprint(std::slice::from_ref(d))
            );
            assert!(r.end_line >= r.start_line, "{name}: inverted line range");
            if r.start_line == r.end_line {
                assert!(
                    r.start_character <= lens[r.start_line as usize] as u32
                        && r.end_character <= lens[r.end_line as usize] as u32
                        && r.end_character >= r.start_character,
                    "{name}: UTF-16 column out of bounds: {:?} (line len {})",
                    fingerprint(std::slice::from_ref(d)),
                    lens[r.start_line as usize]
                );
            }
        }
    }
}

// ── G3/G4/G5: latency budgets at the analysis/symbol layer ────────────

#[test]
fn m5_analysis_latency_p95() {
    let source = corpus()
        .into_iter()
        .find(|(n, _)| *n == "mid_500")
        .map(|(_, s)| s)
        .unwrap();
    let uri = "file:///m5/mid_500.sha";
    for _ in 0..3 {
        lint::analyze(&source, uri);
    }
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        lint::analyze(&source, uri);
        samples.push(t.elapsed().as_micros());
    }
    let p95 = percentile(&mut samples, 0.95);
    assert!(
        p95 <= 150_000,
        "analysis p95 = {}µs exceeds 150ms budget (samples: {:?})",
        p95,
        samples
    );
}

#[test]
fn m5_completion_latency_p95() {
    let source = corpus()
        .into_iter()
        .find(|(n, _)| *n == "mid_500")
        .map(|(_, s)| s)
        .unwrap();
    let uri = "file:///m5/mid_500.sha";
    let pos = (250, 8);
    for _ in 0..3 {
        symbols::complete(&source, uri, pos);
    }
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        symbols::complete(&source, uri, pos);
        samples.push(t.elapsed().as_micros());
    }
    let p95 = percentile(&mut samples, 0.95);
    assert!(
        p95 <= 100_000,
        "completion p95 = {}µs exceeds 100ms budget (samples: {:?})",
        p95,
        samples
    );
}

#[test]
fn m5_hover_latency_p95() {
    let source = "داله سلام(اسم: نص) -> نص { ارجع اسم }\nمتغير س = سلام(\"x\")\n".to_string();
    let uri = "file:///m5/hover.sha";
    let pos = (1, 12); // inside the سلام call on line 1
    for _ in 0..3 {
        symbols::hover(&source, uri, pos);
    }
    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let t = Instant::now();
        symbols::hover(&source, uri, pos);
        samples.push(t.elapsed().as_micros());
    }
    let p95 = percentile(&mut samples, 0.95);
    assert!(
        p95 <= 50_000,
        "hover p95 = {}µs exceeds 50ms budget (samples: {:?})",
        p95,
        samples
    );
}

// ── G6: sidecar RSS on a 10k-line file ─────────────────────────────────

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn lsp_exe() -> std::path::PathBuf {
    let root = repo_root();
    for dir in ["target/debug", "target/release"] {
        for name in ["shahin-lsp.exe", "shahin-lsp"] {
            let p = root.join(dir).join(name);
            if p.exists() {
                return p;
            }
        }
    }
    root.join("target/debug/shahin-lsp")
}

/// Minimal Content-Length framed LSP client over the child's stdio.
struct LspProc {
    child: Child,
    stdin: std::process::ChildStdin,
    reader: BufReader<std::process::ChildStdout>,
}

impl LspProc {
    fn spawn() -> Self {
        let exe = lsp_exe();
        assert!(exe.exists(), "shahin-lsp binary missing: {}", exe.display());
        let mut child = Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("spawn {}: {e}", exe.display()));
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        Self {
            child,
            stdin,
            reader: BufReader::new(stdout),
        }
    }

    fn send(&mut self, msg: &serde_json::Value) {
        let body = serde_json::to_string(msg).unwrap();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
        self.stdin.flush().unwrap();
    }

    /// Read one frame; returns parsed JSON or None on EOF.
    fn recv(&mut self) -> Option<serde_json::Value> {
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => return None,
                Ok(_) => {
                    let t = line.trim_end();
                    if t.is_empty() {
                        break;
                    }
                    if let Some(v) = t.strip_prefix("Content-Length:") {
                        content_length = v.trim().parse().unwrap_or(0);
                    }
                }
                Err(_) => return None,
            }
        }
        let mut body = vec![0u8; content_length];
        self.reader.read_exact(&mut body).ok()?;
        serde_json::from_slice(&body).ok()
    }

    /// Read frames until a publishDiagnostics notification for `uri` arrives.
    fn await_diagnostics(&mut self, uri: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if Instant::now() > deadline {
                return false;
            }
            // The reader is blocking; rely on the child producing output.
            // Poll with a short read timeout is not available on pipes, so we
            // block on recv — the server answers promptly after didOpen.
            match self.recv() {
                Some(msg) => {
                    if msg["method"] == "textDocument/publishDiagnostics"
                        && msg["params"]["uri"].as_str() == Some(uri)
                    {
                        return true;
                    }
                }
                None => return false,
            }
        }
    }
}

impl Drop for LspProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn sample_rss_bytes(pid: u32) -> Option<u64> {
    #[cfg(windows)]
    {
        // tasklist CSV: "name","pid",...,"12,345 K" — the last quoted field is
        // memory in KiB, and the thousands separator is a comma *inside* the
        // quoted field. Split on the quote-comma-quote delimiter, never on a
        // bare comma; keep every digit.
        let out = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.lines().next()?.trim();
        let last = line.rsplit("\",\"").next()?;
        let mem_field = last.trim_end_matches('"');
        let digits: String = mem_field
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if digits.is_empty() {
            return None;
        }
        let kib: u64 = digits.parse().ok()?;
        Some(kib * 1024)
    }
    #[cfg(not(windows))]
    {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().ok()?;
                return Some(kb * 1024);
            }
        }
        None
    }
}

#[test]
fn m5_sidecar_rss_10k_lines_bounded() {
    let source = corpus()
        .into_iter()
        .find(|(n, _)| *n == "ten_thousand_lines")
        .map(|(_, s)| s)
        .unwrap();
    let uri = "file:///m5/big.sha";

    let mut proc = LspProc::spawn();
    proc.send(&serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "processId": null, "rootUri": null, "capabilities": {} }
    }));
    // Read until the initialize response (id == 1).
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        assert!(Instant::now() < deadline, "initialize response timed out");
        let msg = proc.recv().expect("initialize frame");
        if msg["id"] == serde_json::json!(1) {
            break;
        }
    }
    proc.send(&serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    proc.send(&serde_json::json!({
        "jsonrpc": "2.0", "method": "textDocument/didOpen",
        "params": {
            "textDocument": {
                "uri": uri,
                "languageId": "shahin",
                "version": 1,
                "text": source
            }
        }
    }));
    assert!(
        proc.await_diagnostics(uri, Duration::from_secs(30)),
        "publishDiagnostics never arrived for the 10k-line document"
    );

    let rss = sample_rss_bytes(proc.child.id())
        .expect("RSS sampling failed — gate cannot be verified");
    assert!(rss > 0, "RSS sampling returned 0 bytes — parser/sample invalid");
    const LIMIT: u64 = 200 * 1024 * 1024;
    assert!(
        rss <= LIMIT,
        "sidecar RSS = {} bytes exceeds 200MB budget on a 10k-line file",
        rss
    );
    eprintln!(
        "m5_sidecar_rss_10k_lines_bounded: RSS = {} bytes ({} MiB)",
        rss,
        rss / (1024 * 1024)
    );

    proc.send(&serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "shutdown" }));
    proc.send(&serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
}
