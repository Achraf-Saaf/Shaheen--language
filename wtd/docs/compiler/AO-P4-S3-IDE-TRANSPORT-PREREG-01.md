# AO-P4-S3-IDE-TRANSPORT-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (written after read-only baseline measurement, before
any production-code change for this slice).
**Slice:** P4 / S3 — IDE transport (IDE plan **M2**): a supervised,
non-blocking Tauri-side client for the `shahin-lsp` stdio sidecar.
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements on 2026-12-27.

- **B1 — M2 is unimplemented on this tree:** `grep -ci 'lsp'` over
  `shahin_ide/src-tauri/src/lib.rs` returns **0**; no `lsp_*` command is
  registered in `invoke_handler`; `src-tauri/tests/` contains fixtures
  only (no `.rs` test files); no `SHAHIN_LSP*` env var is read anywhere
  in `shahin_ide/`.
- **B2 — the sidecar exists and speaks the frozen S1 contract:**
  `target/debug/shahin-lsp.exe` (8,363,008 bytes) and
  `target/release/shahin-lsp.exe` (4,966,400 bytes) are built; the S1
  controls (`tests/p4_s1_lsp_contract_controls.rs`, 19/19) pin
  initialize/capabilities/didOpen→publishDiagnostics/shutdown/exit over
  stdio `Content-Length` framing.
- **B3 — workspace path security precedent exists:**
  `resolve_workspace_file`/`workspace_root` in `lib.rs` already reject
  absolute/parent-escaping paths, canonicalize, and require
  `starts_with(root)`; M2.5 reuses this discipline for LSP URIs.
- **B4 — command conventions:** `#[tauri::command]` fns returning
  `Result<T, String>` with Arabic error text; `tauri::Builder`
  `invoke_handler` registration; Arabic-first UI strings. No async
  commands exist yet in the backend.
- **B5 — scope guard:** this slice touches only `shahin_ide/src-tauri`
  (new `lsp_client` module + command wrappers + tests). It does NOT
  change the compiler, the `shahin-lsp` protocol, or any frontend file
  (M3 is a later slice). It does NOT claim M3/M5/M6 or P4/P5 closure.

## 1. Contract (frozen)

### 1.1 Sidecar resolution (M2.1)

- Resolution order, first hit wins:
  1. `SHAHIN_LSP_BIN` — explicit override; if set but the path is
     missing/not a file, resolution **fails loudly** (never a silent
     fallback).
  2. `<compiler>/target/debug/shahin-lsp.exe`, then
     `<compiler>/target/release/shahin-lsp.exe` (compiler root via the
     existing `compiler_dir()` helper; `SHAHIN_COMPILER_DIR` honoured).
  3. Bundled resource candidate passed in by the caller
     (`<resource_dir>/shahin-lsp.exe`) — accepted only if it exists.
- The resolver is a pure function over injected candidates so every
  branch is unit-testable without a Tauri runtime.

### 1.2 Process supervisor (M2.2)

- `LspClient` spawns the resolved sidecar with piped stdin/stdout/stderr.
- stdout is read on a dedicated thread that parses `Content-Length`
  frames and classifies each message as response (has `id`) or
  notification (has `method`). Malformed frames are skipped, never
  fatal; the reader thread ends on EOF.
- stderr lines are captured and forwarded to the `lsp://log` sink.
- Requests carry monotonic ids and a caller-chosen timeout; a response
  is matched by `id`; a timeout or EOF returns an error, never hangs.
- Stale-request cancellation: every request is tagged with the
  document version current at send time; a response whose tag is older
  than the document's live version is dropped before delivery.
- `didChange` coalescing is a frontend concern (M3.7); the supervisor
  only guarantees stale responses cannot be delivered.
- `shutdown` sends `shutdown`, awaits the null result, sends `exit`,
  waits briefly, then kills. `Drop`/`stop` kills the child; on Windows
  the kill is a tree kill (`taskkill /PID <pid> /T /F`) so no grandchild
  survives.
- Crash → the manager reports `degraded`; an explicit `lsp_start`
  (or auto-restart on next command, frozen choice: **explicit restart
  only**) spawns a fresh sidecar. No silent infinite restart loop.

### 1.3 Commands and events (M2.3/M2.4)

- Async commands registered in `invoke_handler`:
  `lsp_start`, `lsp_stop`, `lsp_status`, `lsp_did_open`,
  `lsp_did_change`, `lsp_did_close`, `lsp_completion`, `lsp_hover`,
  `lsp_definition`, `lsp_references`, `lsp_rename`, `lsp_symbols`.
- Every document-addressing command takes a `file://` URI (or workspace-
  relative path) that must resolve **inside the workspace root** —
  the same canonicalize + `starts_with` discipline as
  `resolve_workspace_file`; `..`, absolute-outside, and symlink escapes
  are rejected loudly.
- Events emitted on the Tauri event bus: `lsp://diagnostics`
  (publishDiagnostics params verbatim), `lsp://status`
  (`starting|ready|degraded|stopped` + last latency ms),
  `lsp://log` (stderr line). In tests the sink is an injected channel —
  no Tauri runtime required.
- LSP payloads cross the boundary as `serde_json::Value`; the backend
  does not interpret diagnostic content.

### 1.4 Security (M2.5)

- Only the resolved sidecar path is executed; no shell interpolation
  anywhere in the spawn path (`Command::new(exe)` with arg vector).
- `SHAHIN_LSP_BIN` is honoured verbatim (it is an explicit user override)
  but a nonexistent/invalid value is a hard error.
- Workspace containment is enforced before any `didOpen`/request is
  forwarded; the sidecar never receives a path outside the workspace.

## 2. Planned controls (frozen; ≥10; debug + release of `shahin_ide`)

`shahin_ide/src-tauri/tests/lsp_transport.rs` (integration) plus unit
tests inside the new module. The happy-path protocol tests spawn the
**real** `shahin-lsp.exe` resolved through the same resolver under test.

1. `resolve_explicit_override_wins` — `SHAHIN_LSP_BIN` pointing at the
   real debug sidecar resolves to it.
2. `resolve_explicit_missing_fails_loudly` — override to a nonexistent
   path → `Err`, no fallback.
3. `resolve_target_debug_then_release` — with no override, the debug
   candidate wins when present; release is the fallback.
4. `resolve_bundled_last_and_requires_file` — bundled candidate used
   only when earlier candidates miss and the file exists.
5. `spawn_initialize_capabilities` — real sidecar: `initialize` →
   `result.capabilities` object; `shutdown`+`exit` → clean exit.
6. `did_open_publishes_diagnostics_event` — didOpen of a program with an
   undefined name yields exactly one `publishDiagnostics` notification
   on the injected sink with `E-UNKNOWN-NAME`.
7. `did_change_clears_and_republishes` — change to a clean program
   republishes an empty diagnostics array for the same URI.
8. `request_timeout_returns_error` — after `shutdown`/`exit`, a further
   request returns a timeout/EOF error, never hangs.
9. `crash_marks_degraded_and_explicit_restart_recovers` — kill the
   sidecar mid-session → status `degraded`; `lsp_start` respawns and
   `initialize` succeeds again.
10. `uri_outside_workspace_rejected` — `file:///C:/Windows/x.sha` and a
    `..`-escaping relative path are rejected before reaching the wire.
11. `stale_response_dropped` — a response tagged with an older document
    version is not delivered to the caller.
12. `malformed_frame_does_not_kill_reader` — inject a garbage
    `Content-Length` frame followed by a valid one; the valid message is
    still delivered.
13. `stderr_lines_reach_log_sink` — sidecar stderr output appears on the
    `lsp://log` channel (spawn with a stderr-writing probe or assert the
    plumbing with a fake child command).
14. `no_shell_interpolation` — the spawn path is `Command::new(exe)`
    with an argv vector; a static/source assertion plus a resolution
    test with a path containing spaces/metacharacters proves no shell.

Unit tests inside the module may add coverage but do not replace the
integration list.

## 3. Planned mutation gate (frozen; ≥4; killed + byte-identical restore)

Catalog: `tools/mutations/p4-s3-ide-transport-2026-12-27.json`; each
mutation's `cargo` args use
`--manifest-path shahin_ide/src-tauri/Cargo.toml`.

1. `p4s3-explicit-override-silent-fallback` — resolver ignores a bad
   `SHAHIN_LSP_BIN` and falls through; kills controls 2/10.
2. `p4s3-frame-parser-drops-all` — reader thread discards every frame;
   kills controls 5/6.
3. `p4s3-workspace-containment-removed` — URI validation accepts `..`;
   kills control 10.
4. `p4s3-request-never-times-out` — request waits forever; kills
   control 8.
5. `p4s3-stale-response-delivered` — version check removed; kills
   control 11.

## 4. Full-chain and closure rules

- Controls green in `cargo test` (debug) and `cargo test --release`
  inside `shahin_ide/src-tauri`; mutation gate killed/restored.
- The **root compiler chain is unaffected** (no `src/`/`tests/` change
  in the repo root); still record that `git status` shows no compiler
  source drift and the live20 freeze remains valid.
- Frontend `npm test` is unaffected (no `shahin_ide/src` change); run it
  once as a regression check if the toolchain is present, else record
  why skipped.
- Closure docs: `docs/compiler/RESULTS_P4_S3_IDE_TRANSPORT.md` +
  `MILESTONE_P4_S3.md`, STATUS/PLAN/TODO updates, snapshot freeze
  (`diff_count=0` over the same `.rs` corpus — `src-tauri` files are
  included), then commit/push under explicit authorization with
  explicit paths only.
- No threshold relaxed; measured gaps are fixed or declared.

## 5. Declared boundaries (frozen, measured; not relaxed)

- Transport only: no diagnostics rendering, no completion item shaping,
  no frontend wiring (M3), no packaging/bundling of the sidecar into the
  installer (M6).
- Single sidecar per workspace; no multi-root, no workspace index.
- Restart is explicit (`lsp_start` after `degraded`), not automatic.
- `didChange` coalescing/debounce stays frontend-side (M3.7).
- Windows measured; POSIX unmeasured (same standing boundary as S1).
- P4 and P5 remain open; `CAUTION` remains.
