# RESULTS — P4/S4: IDE frontend (IDE plan M3 part 1)

**Date:** 2026-12-29 · **Slice:** P4/S4 = IDE milestone **M3 part 1**
(CodeMirror ↔ LSP wiring: diagnostics gutter, completion, hover,
session lifecycle) · **Status:** S4 slice closed by measurement
(jsdom/node oracle + mutation gate); **P4 and P5 are not closed** ·
**`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force**.

## 1. What was built

All production changes are inside `shahin_ide/` plus the shared
mutation-gate runner — the compiler (`src/`, `tests/` at repo root)
is untouched by this slice.

- `shahin_ide/src/lspSession.ts` (new, 275 lines) — framework-free
  session controller: `invoke`/`listen` injected (Tauri bindings in
  the app, fakes in tests). `start/stop/refreshStatus`, document
  lifecycle (`openDocument`/`changeDocument`/`closeDocument`),
  300 ms-debounced `didChange` coalescing to the latest text per URI
  + `flushChanges()`, per-URI `publishDiagnostics` store with
  `diagnosticsFor`/`onDiagnostics`, bounded log ring, and
  `whenReady()` so document notifications never race `initialize`
  (bounded 15 s wait, then the backend error surfaces loudly).
  Requests reject immediately unless `status === "ready"` — never
  queue, never hang (prereg §1.1).
- `shahin_ide/src/shahinLsp.ts` (new, 305 lines) — CodeMirror
  extension factories, all lazy through `LspBindingSource` +
  `lspBindingFacet` because the session is created asynchronously
  after mount:
  - **M3.1 lint:** `lintGutter()` + `linter` fed by
    `session.diagnosticsFor(getUri())`; LSP `{line,character}`
    (UTF-16) maps to `doc.line(line+1).from + character` directly;
    severity 1/2/3/4 → error/warning/info/hint; empty array clears;
    zero-width ranges widen to line end. `refreshLspLint(view)` is
    called from the session's `onDiagnostics` so the gutter repaints
    without an edit.
  - **M3.2 completion:** `lspCompletionSource` returns `null` unless
    ready → `createShahinExtensions({ lsp })` gates the local
    `completeShahin` lexicon off while ready (override sources are
    merged by CM, so gating is the only suppression); `textEdit`
    ranges applied via an `apply` function, `insertTextFormat: 2`
    becomes `snippetCompletion`, `filterText`/`sortText` carried,
    `command`/`additionalTextEdits` not executed (prereg §5).
  - **M3.3 hover:** `hoverTooltip` → `lsp_hover`; `MarkupContent`/
    `MarkedString` → plain text → `markdownToSafeHtml` escapes ALL
    HTML first, then applies only `**bold**`, `` `code` ``,
    newline→`<br>` — raw HTML/JS can never reach the DOM.
- `shahin_ide/src/shahinCodeMirror.ts` — `createShahinExtensions`
  accepts `{ lsp?: LspBinding | LspBindingSource }`, normalizes to a
  lazy resolver, contributes `lspBindingFacet`, the lint extensions,
  the LSP completion source ahead of the gated local source, and the
  hover source.
- `shahin_ide/src/ShahinCodeMirrorEditor.tsx` — optional `lsp` /
  `lspSession` props; subscriptions repaint lint when
  `publishDiagnostics` arrives.
- `shahin_ide/src/App.tsx` — one `LspSession` per app lifetime
  (created in an effect, disposed on unmount); `lsp_start` on
  workspace select/default-workspace load; `didClose`+`didOpen` on
  file switch/create; `didChange` from the editor `onChange`;
  `flushChanges()` before save. `workspaceFileUri` builds the same
  `file:///` URI shape the backend echoes in diagnostics.
- `shahin_ide/package.json` — `@codemirror/lint` ^6, `jsdom` dev
  dep, `test:lsp` chained into `test`.
- `tools/source_mutation_gate.py` — new optional `runner` field
  (default `cargo`); `runner: "node"` entries run
  `node --test-reporter=tap <node argv>` under an optional repo-
  relative `cwd`, with TAP `not ok`/`# pass`/`# fail` parsing for
  kill detection and totals (prereg §3 frozen choice).

## 2. Controls — `scripts/lsp-session.test.mjs` + `scripts/lsp-cm.test.mjs`

15 node tests (jsdom for the CM suite), all green:

| Prereg control | Test(s) | Result |
|---|---|---|
| 1 start/status events | `session_start_ready_and_status_events` | pass |
| 2 degraded ≠ clean | `session_degraded_is_never_no_problems` | pass |
| 3 request rejects not-ready | `session_request_rejects_when_not_ready` | pass |
| 4 open/change/close payloads | `session_open_change_close_payloads` | pass |
| 5 debounce coalesces | `session_debounce_coalesces_rapid_edits` | pass |
| 6 diagnostics per URI | `session_diagnostics_stored_per_uri` (+ `session_onDiagnostics_fires_per_publish`, `session_flush_changes_sends_pending_edit` extra) | pass |
| 7 UTF-16 range on Arabic+emoji | `lint_utf16_range_on_arabic_emoji_line` | pass |
| 8 severity map + empty clears | `lint_severity_mapping_and_empty_clears` | pass |
| 9 LSP replaces local when ready | `completion_lsp_replaces_local_when_ready` | pass |
| 10 local fallback not ready | `completion_local_fallback_when_not_ready` | pass |
| 11 no duplicates | `completion_no_duplicates` | pass |
| 12 hover sanitize | `hover_shows_type_and_sanitizes_html` | pass |
| 13 no session → no crash | `hover_returns_null_without_session` | pass |

Note on control 9: it types `دال` — a prefix the local lexicon
answers — precisely so the suppression gate is exercised; a prefix
local cannot answer would let the "local not suppressed" mutation
survive vacuously (observed and fixed, see §3).

## 3. Mutation gate — `tools/mutations/p4-s4-ide-frontend-2026-12-27.json`

**4/4 killed, 4/4 restored byte-identical**
(`target/mutation_gate/report.json`; first full run was 3/4 — see
below).

| Mutation | Killer | Result |
|---|---|---|
| `p4s4-debounce-disabled` (stale timers not cancelled) | `session_debounce_coalesces_rapid_edits` | KILLED |
| `p4s4-lint-offset-off-by-one` (`+ character` dropped) | `lint_utf16_range_on_arabic_emoji_line` | KILLED |
| `p4s4-hover-html-unsanitized` (`<` not escaped) | `hover_shows_type_and_sanitizes_html` | KILLED |
| `p4s4-local-completion-not-suppressed` | `completion_lsp_replaces_local_when_ready` | KILLED (after control fix) |

**Honest record:** the first `--run` reported `p4s4-local-completion-
not-suppressed` SURVIVED — the control typed `مر`/`alp`, prefixes the
Arabic-keyword local lexicon cannot answer, so ungating `completeShahin`
changed nothing observable. The control was strengthened to type `دال`
(local answers `دالة`), after which the mutation dies as designed.
No threshold was relaxed; the survivor was a weak oracle, now pinned.

## 4. Full chain

- `npm test` (shahin_ide): **60/60 pass** — rtl 11, ranges 13,
  bidi-cm 15, lexicon 6, lsp 15.
- `npm run build` (`tsc && vite build`): **green** — types compile,
  bundle builds (629 kB chunk warning is pre-existing).
- `npm run test:tauri` (src-tauri regression, untouched lib):
  **26 unit + 14 lsp_transport + 0 doc — all pass** (debug).
- Root compiler chain: **not re-run** — zero `src/`/`tests/` changes;
  `live21` remains the compiler-side record, `live22` (§6) re-freezes
  the whole tree including the new frontend files' `.rs` corpus.

## 5. Declared boundaries (prereg §5, unchanged)

- No rename/`WorkspaceEdit` application, no references view, no
  outline panel, no status-bar widget — **S5 (M3 part 2)**.
- Diagnostics come from the session's event store; the linter does
  not re-request per keystroke.
- `getUri()` supplies the workspace-relative path; `file://` URIs are
  not percent-decoded (backend boundary, same as S3).
- Hover renders a sanitized markdown subset only.
- jsdom is the DOM oracle, not a real webview; **manual E2E inside
  the Tauri shell remains the M3 exit criterion** (prereg exit:
  "manual E2E + no duplicate diagnostics").
- Windows measured; POSIX frontend unmeasured.
- **P4 and P5 remain open; `CAUTION` remains.**

## 6. Freeze of record + frontend hashes

- `%TEMP%\shahin_snap_live22_20261229` +
  `%TEMP%\snap_live22_hashes_20261229.txt` — **610/610 `.rs`,
  `diff_count=0`** vs the snapshot copy (same exclusions as live21:
  `.git`, `target*`, `node_modules`, `dist`; `.build-temp` mock
  sources included as before — count moved 608→610 because the
  S3/S4 test runs left two additional mock-sidecar dirs).
- Frontend/tooling files are outside the `.rs` corpus; their
  SHA-256 at freeze:

| File | SHA-256 |
|---|---|
| `docs/compiler/AO-P4-S4-IDE-FRONTEND-PREREG-01.md` | `B76D5620BBEC1B87DC7E37E350E9FCB91B645F851452A2F667332E6A91DFA8E4` |
| `shahin_ide/src/lspSession.ts` | `8E806AB1083CEA1DB4103A23A8B2933B7F7A38A4C6FE9E54CBB72A9700D8AD03` |
| `shahin_ide/src/shahinLsp.ts` | `1D73CE6616381D1F692A2C95F3A5E2E9CC0B0E9D56F989442A85CE9523175AB9` |
| `shahin_ide/src/App.tsx` | `E7EC0E1B41EE5A5A1D4CF651BB655EF6E278F5D5F9E24BE8F2C9ECA2F389BB8D` |
| `shahin_ide/src/ShahinCodeMirrorEditor.tsx` | `2FB8FF9780ECC1902780A752FD90350A9F16D447BBDE10B49F480A52AFD080B0` |
| `shahin_ide/src/shahinCodeMirror.ts` | `EAE81BD2DFACD7F639E433A379B224C5B607AC6551B32AF090F356A7A1C433AF` |
| `shahin_ide/scripts/lsp-session.test.mjs` | `6889DA8CC5D4A3E7857DF58AF3BEFFEE927ABC3C34326BEDBFB54E6D2A7CAECD` |
| `shahin_ide/scripts/lsp-cm.test.mjs` | `7BD9A0140C56F0835E70225505622AD6BA15C155980AF65E69F3B01F8EAAD5B7` |
| `shahin_ide/package.json` | `3CC90379608E43EE6C89674C214E72565DE79FC1D92F763DCC5FD08C5A78FA42` |
| `tools/source_mutation_gate.py` | `EC8B417C1EC893BEDB720D7544F2B4649B6EA360D1DFB315F78D5A9578F71F93` |
| `tools/mutations/p4-s4-ide-frontend-2026-12-27.json` | `C240A77962B899CB2E55C90D82B6E4B6024564984589DD0B3FD757495A69B010` |
