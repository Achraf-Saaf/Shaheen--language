# MILESTONE — P4/S3: IDE transport (IDE plan M2)

**Date:** 2026-12-27 · **Status:** S3 slice closed by measurement in
debug and release; **P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Sidecar resolution order + loud failure | Measured | `SHAHIN_LSP_BIN` → `target/debug` → `target/release` → bundled; bad override = hard error, never silent fallback |
| `Content-Length` framing reader | Measured | dedicated thread; malformed header/non-JSON body skipped, never fatal; EOF drains pending + fires exit once |
| Request/response matching + timeouts | Measured | monotonic ids, per-request oneshot, caller-bounded `recv_timeout`; post-shutdown request errors in <5s, never hangs |
| Stale-response cancellation | Measured | `(uri, version)` tags; older-version responses dropped as `stale_response`; live-version delivered |
| Diagnostics event flow | Measured | didOpen → `lsp://diagnostics` with `E-UNKNOWN-NAME`; didChange → cleared republish |
| Crash → degraded → explicit restart | Measured | kill → `degraded` status event + command refusal; `lsp_start` respawns and re-initializes |
| Workspace path security | Measured | `..`, absolute-outside, `file:///C:/…` rejected before the wire; canonical containment reused |
| No shell interpolation | Measured | `Command::new(exe)` argv-only spawn; static source pin + spaced/metachar path exec test |
| stderr → `lsp://log` | Measured | mock sidecar stderr lines arrive on the log channel |
| Twelve `lsp_*` commands registered | Measured | all doc requests route and return LSP payloads (server errors tolerated, transport errors fail) |
| S3 controls, debug | **14/14 + 5 unit** | 6.25s |
| S3 controls, release | **14/14 + 5 unit** | 5.90s |
| Mutation gate | **5/5 killed, 5/5 restored byte-identical** | `tools/mutations/p4-s3-ide-transport-2026-12-27.json` → `target/mutation_gate/report.json` |
| Frontend `npm test` regression | **45/45 pass** | after `npm ci` + `lexicon:gen` (pre-existing jsdom/lexicon drift fixed) |
| Freeze | Done | `live21_20261227` — **608/608** `.rs`, `diff_count=0` |

## Incidental fixes inside the slice

- `shahin_ide/src-tauri/Cargo.toml`: empty `[workspace]` table — the
  IDE backend had been unbuildable since `1bf0af6b` (root workspace
  declaration); every cargo command failed workspace discovery.
- `shahin_ide/src/shahinLexicon.generated.js`: regenerated — F3
  `خليه_ملكيه_*` builtins were missing from the editor lexicon.
- `shahin_ide/scripts/vcenv-run.ps1`: VC-env wrapper so the mutation
  gate's plain `cargo` can link the IDE test binaries.

## Declared limits (per prereg §5, unchanged)

- Transport only — no UI, no diagnostics rendering, no completion
  shaping (**M3**), no bundling/installer (**M6**).
- One sidecar per workspace; explicit restart only; no auto-restart.
- Server→client requests surfaced but unanswered (none per S1 contract).
- `file://` URIs not percent-decoded.
- Windows measured; POSIX unmeasured.
- **P4 and P5 remain open; `CAUTION` remains.**

## Evidence

- Preregistration (frozen):
  `docs/compiler/AO-P4-S3-IDE-TRANSPORT-PREREG-01.md`
  (SHA-256 `2D991B811D883DF919B41FB2637301F635BCF6862A0FE88ACD892D4C40C1D630`).
- Results: `docs/compiler/RESULTS_P4_S3_IDE_TRANSPORT.md`.
- Controls: `shahin_ide/src-tauri/tests/lsp_transport.rs`.
- Mutation manifest:
  `tools/mutations/p4-s3-ide-transport-2026-12-27.json`.
- Freeze: `%TEMP%\shahin_snap_live21_20261227` +
  `%TEMP%\snap_live21_hashes_20261227.txt` (**608/608** `.rs`,
  `diff_count=0`).
