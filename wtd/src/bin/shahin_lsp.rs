// ═══════════════════════════════════════════════════════════════════════
// shahin-lsp — Shahin language server sidecar (JSON-RPC over stdio).
//
// Spawns the in-process LspServer/LspTransport from the shahin crate and
// serves LSP on stdin/stdout using Content-Length framing. Exits 0 on
// clean EOF or after a shutdown+exit exchange; transport errors are
// reported on stderr and exit non-zero.
// ═══════════════════════════════════════════════════════════════════════

use shahin::lsp_server::{LspServer, LspTransport};

#[tokio::main]
async fn main() {
    // P4/S8 (M6): `--version` prints the crate version and exits before the
    // stdio server loop — used by the IDE's sidecar-pair handshake probe.
    if std::env::args().any(|a| a == "--version") {
        println!("shahin-lsp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let transport = LspTransport::new(LspServer::new());
    if let Err(e) = transport.run_stdio().await {
        eprintln!("shahin-lsp: {e}");
        std::process::exit(1);
    }
}
