# RESULTS — P4/S3: IDE transport (IDE plan M2)

**Date:** 2026-12-27 · **Slice:** P4/S3 = IDE milestone **M2** (supervised
`shahin-lsp` sidecar inside the Tauri backend) ·
**Status:** S3 slice closed by measurement in debug and release;
**P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## 1. What was built

All production changes are inside `shahin_ide/` — the compiler
(`src/`, `tests/` at repo root) is untouched by this slice.

- `shahin_ide/src-tauri/src/lsp_client.rs` (new, ~1000 lines):
  - `resolve_sidecar` — explicit `SHAHIN_LSP_BIN` → `target/debug` →
    `target/release` → bundled candidate; a bad explicit override is a
    hard error, never a silent fallback (prereg §1.1).
  - `LspClient` — piped-stdio child, dedicated `Content-Length` framing
    reader thread, per-request oneshot matching by id, caller-bounded
    `recv_timeout`, stderr capture → `_stderr` pseudo-notifications,
    document-version tags for stale-response cancellation, graceful
    `shutdown`/`exit` then `taskkill /PID /T /F` tree-kill on Windows,
    `Drop` kills the tree (prereg §1.2).
  - `LspManager` — one sidecar + one workspace + injected event sink;
    status machine `stopped|starting|ready|degraded`; explicit restart
    only (no silent restart loop); `uri_to_workspace_path` enforces
    canonicalized workspace containment for every document command
    (prereg §1.3/§1.4).
- `shahin_ide/src-tauri/src/lib.rs` — `pub mod lsp_client`; twelve
  async commands (`lsp_start/stop/status/did_open/did_change/did_close/
  completion/hover/definition/references/rename/symbols`) registered in
  `invoke_handler`, each wrapping the manager in `spawn_blocking`; the
  manager is created in `setup()` with a sink emitting
  `lsp://diagnostics`, `lsp://status`, `lsp://log`, `lsp://notification`
  on the Tauri event bus.
- `shahin_ide/src-tauri/Cargo.toml` — appended an empty `[workspace]`
  table. **Pre-existing breakage fixed:** since `1bf0af6b` moved `xtask`
  into the root workspace, every cargo command under `src-tauri` failed
  with "believes it's in a workspace"; the IDE backend had not been
  buildable in-tree since. The empty table is the standard opt-out and
  does not touch the root manifest.
- `shahin_ide/scripts/vcenv-run.ps1` (new) — runs an arbitrary command
  under the same VsDevCmd/MSVC-linker environment `rust-env.ps1`
  establishes; required because the mutation gate invokes plain `cargo`.
- `shahin_ide/src/shahinLexicon.generated.js` — regenerated
  (`npm run lexicon:gen`): the F3 owned-cell builtins
  (`خليه_ملكيه_*`) were missing from the editor lexicon — a real
  pre-existing drift found by the npm regression gate, now current
  (96 keywords, 61 types, 19 constants, 407 builtins).

## 2. Controls — `shahin_ide/src-tauri/tests/lsp_transport.rs`

14 integration controls + 5 unit tests inside `lsp_client.rs`
(`take_frame` need-more/malformed/body, `classify` routing incl.
server→client requests, `rpc_body` null-params omission).

Process-level controls spawn the **real** `target/debug/shahin-lsp.exe`
resolved through the same `resolve_sidecar` under test; hostile-peer
controls (malformed frames, stderr) use a purpose-built mock sidecar
compiled once by `rustc` inside the test (`MOCK_RS`).

| # | Control | Result |
|---|---------|--------|
| 1 | explicit override wins | pass |
| 2 | bad `SHAHIN_LSP_BIN` fails loudly | pass |
| 3 | target/debug → target/release ordering | pass |
| 4 | bundled last, must be a file | pass |
| 5 | spawn → initialize → capabilities → clean shutdown | pass |
| 6 | didOpen → `lsp://diagnostics` with `E-UNKNOWN-NAME` | pass |
| 7 | didChange → cleared diagnostics republished | pass |
| 8 | request after shutdown errors, never hangs | pass |
| 9 | kill → `degraded` → commands refused → explicit restart recovers | pass |
| 10 | `..`, absolute-outside, `file:///C:/…` rejected before the wire | pass |
| 11 | stale-tagged response dropped; live-tagged delivered | pass |
| 12 | garbage frame + non-JSON body skipped; valid response delivered | pass (mock) |
| 13 | stderr lines reach `lsp://log` | pass (mock) |
| 14 | no shell interpolation (static source pin + spaced-path exec) | pass |
| + | all six doc requests route and return LSP payloads | pass |

**Debug:** `cargo test` (via `rust-env.ps1`) — lib 26+5 unit tests green,
`lsp_transport` **14/14** (6.25s), 0 failures overall.
**Release:** `cargo test --release` — lib 26+5 green,
`lsp_transport` **14/14** (5.90s), 0 failures overall.

## 3. Mutation gate

`tools/mutations/p4-s3-ide-transport-2026-12-27.json` —
**5/5 killed, 5/5 restored byte-identical**
(`target/mutation_gate/report.json`):

| Mutation | Killed by |
|---|---|
| explicit-override silent fallback | `p4s3_resolve_explicit_missing_fails_loudly` |
| responses never classified | `p4s3_spawn_initialize_capabilities_clean_shutdown`, `p4s3_malformed_frames_…` (+7 more) |
| workspace containment removed | `p4s3_uri_outside_workspace_rejected` |
| request timeout broken (1ms) | `p4s3_spawn_initialize_capabilities_clean_shutdown`, `p4s3_doc_requests_…` (+7) |
| stale check weakened (`>` → `>=`) | `p4s3_stale_response_dropped_fresh_delivered`, `p4s3_doc_requests_…` |

Gate notes recorded honestly:
- First `--run` attempt: `p4s3-responses-never-classified` SURVIVED
  because `cargo test --lib --test lsp_transport` stops after the first
  failing target — the lib unit test failed but the integration target
  never ran. Cargo args were corrected to `--test lsp_transport` only
  and the gate re-run clean (5/5). This is a harness-ordering artifact,
  not a weakened control.
- The "never times out" defect class was mutated as a broken (1ms)
  timeout rather than `recv()`-forever, which could hang the gate
  itself; documented in the manifest note.

## 4. Regression scope (prereg §4)

- **Root compiler chain:** this slice changes no `src/` or `tests/` file
  at repo root — `git status` for the slice commit shows zero compiler
  drift; the live20 freeze remains the compiler-side record and
  live21 (below) re-freezes the whole tree including `src-tauri`.
- **Frontend `npm test`:** initially red on two counts, both
  environmental/pre-existing, now green after `npm ci` +
  `lexicon:gen`: 11 + 13 + 15 + 6 = **45/45 pass, 0 fail**.
  - `codemirror-bidi` needed `jsdom` — `node_modules` was empty;
    `npm ci` installed 152 packages (esbuild postinstall not approved —
    tests still pass).
  - `lexicon-drift` caught the missing `خليه_ملكيه_*` builtins (F3
    drift); regenerated file committed with this slice.
- Parallel agent activity during the slice: POSIX codegen port committed
  as `73acfc8b` (theirs, not part of this slice); transient uncommitted
  `build.rs`/`target-s2` churn observed during freezing — freeze was
  re-taken after it settled (`diff_count=0`).

## 5. Declared boundaries (prereg §5 — unchanged, measured)

- Transport only: no diagnostics rendering, no completion shaping, no
  frontend wiring (**M3**), no sidecar bundling/installer work (**M6**).
- One sidecar per workspace; single-root; restart is explicit only.
- `didChange` coalescing/debounce remains a frontend concern (M3.7);
  the supervisor guarantees only that stale responses are dropped.
- Server→client requests are surfaced as `lsp://notification`
  `_server_request` events, never answered — `shahin-lsp` sends none per
  the frozen S1 contract.
- `file://` URIs are not percent-decoded (paths with `%20`-style escapes
  are not rewritten); the frontend sends plain paths.
- Windows measured; POSIX unmeasured (same standing boundary as S1).
- **P4 is not closed** (M3 frontend integration, M4+ remain); **P5 not
  run**; `CAUTION` remains.

## 6. Evidence

- Preregistration (frozen before production changes):
  `docs/compiler/AO-P4-S3-IDE-TRANSPORT-PREREG-01.md`
  SHA-256 `2D991B811D883DF919B41FB2637301F635BCF6862A0FE88ACD892D4C40C1D630`.
- Production: `shahin_ide/src-tauri/src/lsp_client.rs`
  SHA-256 `7E46B4592DAF07B8371BF0415D1159F94E2B14FBEA14215FC14E5CB1BB6104CD`;
  `shahin_ide/src-tauri/src/lib.rs` (command wrappers + registration);
  `shahin_ide/src-tauri/Cargo.toml` (workspace opt-out).
- Controls: `shahin_ide/src-tauri/tests/lsp_transport.rs`
  SHA-256 `8AE60B335D59BE7A83A51C3FE0CF84AD31B5EFBED874C73C191FBFD0EFF8AE`.
- Mutation manifest SHA-256
  `39FBB45E7C92D89592C2C9D46831D53EEE84A64A2DC9B4884B1810244C45E5DA`;
  report `target/mutation_gate/report.json` (5/5 killed, 5/5 restored).
- Freeze of record: `%TEMP%\shahin_snap_live21_20261227` +
  `%TEMP%\snap_live21_hashes_20261227.txt` — **608/608 `.rs`,
  `diff_count=0`** (excludes `target*/`, `node_modules/`, `.git/`).
- Test logs: `rust-env.ps1 test` debug + `--release` runs above;
  mutation per-entry logs under `target/mutation_gate/`.
