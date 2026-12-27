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
    let transport = LspTransport::new(LspServer::new());
    if let Err(e) = transport.run_stdio().await {
        eprintln!("shahin-lsp: {e}");
        std::process::exit(1);
    }
}
