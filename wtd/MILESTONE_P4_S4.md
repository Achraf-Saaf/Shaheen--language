# MILESTONE — P4/S4: IDE frontend (IDE plan M3 part 1)

**Date:** 2026-12-29 · **Status:** S4 slice closed by measurement
(jsdom/node + mutation gate); **P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## What was measured

| Item | Status | Evidence |
|---|---|---|
| Session lifecycle (`start/stop/status`) | Measured | `lsp_start` invoked with workspaceDir; `lsp://status` events flip `session.status`; degraded never reads as clean |
| Requests gated on ready | Measured | reject immediately when not ready; zero invoke sent (control 3) |
| Document notifications | Measured | didOpen/didChange/didClose payloads exact; 300 ms debounce coalesces N edits → 1 latest-text call; `flushChanges` on save |
| Diagnostics store | Measured | per-URI isolation, empty publish clears, `onDiagnostics` repaint hook |
| M3.1 lint gutter | Measured | UTF-16 `{line,character}` → CM offsets exact on Arabic+emoji line; severity 1–4 mapped; empty clears |
| M3.2 completion | Measured | LSP replaces local while ready (local fully suppressed — override sources merge); local answers when not ready; no duplicates; `textEdit`/snippet/`insertTextFormat:2` honored |
| M3.3 hover | Measured | sanitized markdown subset; `<script>`/`<img onerror>` never reach the DOM; markup→plain-text extraction |
| Lazy binding | Measured | session created post-mount; facet/resolver pattern means extensions built at mount see the live binding |
| S4 controls | **15/15 pass** | `lsp-session.test.mjs` 8 + `lsp-cm.test.mjs` 7, node `--experimental-strip-types` + jsdom |
| Mutation gate | **4/4 killed, 4/4 restored byte-identical** | `tools/mutations/p4-s4-ide-frontend-2026-12-27.json` → `target/mutation_gate/report.json` (node runner added to the gate) |
| Frontend chain | **60/60 `npm test`, `tsc && vite build` green** | rtl 11 + ranges 13 + bidi 15 + lexicon 6 + lsp 15 |
| src-tauri regression | **26 unit + 14 transport, all pass** | lib untouched; run once per prereg §4 |
| Freeze | Done | `live22_20261229` — **610/610** `.rs`, `diff_count=0`; frontend hashes in RESULTS §6 |

## Incidental changes inside the slice

- `tools/source_mutation_gate.py`: optional `runner`/`cwd`/`node`
  fields + TAP parsing — required by the frozen prereg §3 choice for
  frontend mutations; cargo path unchanged and still default.
- Control strengthening (honest): `completion_lsp_replaces_local_
  when_ready` now types `دال` so the suppression gate is actually
  exercised — the first mutation run exposed the vacuous oracle.

## Declared limits (per prereg §5, unchanged)

- No rename/`WorkspaceEdit`, no references view, no outline panel,
  no status-bar widget — **S5 (M3 part 2)**.
- Diagnostics are push-based from the session store; no per-keystroke
  re-request.
- `file://` URIs not percent-decoded; `getUri()` is the workspace
  boundary.
- Hover = sanitized markdown subset; jsdom is the DOM oracle —
  **manual E2E in the Tauri shell is still owed for M3 exit**.
- Windows measured; POSIX frontend unmeasured.
- **P4 and P5 remain open; `CAUTION` remains.**

## Evidence

- Preregistration (frozen):
  `docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md`
- Results: `docs/compiler/RESULTS_P4_S4_IDE_FRONTEND.md`
- Mutation report: `target/mutation_gate/report.json`
- Freeze: `%TEMP%\shahin_snap_live22_20261229` +
  `%TEMP%\snap_live22_hashes_20261229.txt`
