# AO-P4-S4-IDE-FRONTEND-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (written after read-only baseline measurement, before
any production-code change for this slice).
**Slice:** P4 / S4 — IDE milestone **M3 part 1**: the CodeMirror-facing
half of frontend LSP integration (language features). Workspace-edit
application, outline panel, and status-bar UI are **M3 part 2 (S5)**.
**Date:** 2026-12-27.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 0. Provenance and baseline measurement (measured, not hidden)

All baseline probes below were read-only measurements on 2026-12-27.

- **B1 — the backend half exists and is measured:** P4/S3 (`7fabc481`)
  registered twelve `lsp_*` commands and emits `lsp://diagnostics`,
  `lsp://status`, `lsp://log`, `lsp://notification` events; controls
  14/14 + mutation 5/5 are on record.
- **B2 — the frontend has no LSP wiring:** `grep -n 'lsp_'` over
  `shahin_ide/src/` returns 0 hits; `App.tsx` invokes only
  `get_default_workspace`, `read_file`, `save_file`, `list_files`,
  `run_shahin_code`, `compiler_status`, `build_compiler`. The editor
  (`ShahinCodeMirrorEditor.tsx`, 88 lines) receives `value/onChange/
  onCursorChange` only.
- **B3 — local completion exists:** `shahinCodeMirror.ts` builds a
  static `completionOptions` list (snippets + keywords + types +
  `BUILTINS`) behind `completeShahin`, Arabic-normalized matching.
- **B4 — test infrastructure:** `node --test` scripts under
  `shahin_ide/scripts/*.test.mjs`; `codemirror-bidi.test.mjs` already
  boots jsdom + a real `EditorView` with `createShahinExtensions()`.
  `@codemirror/lint` is **not** in `package.json` — it must be added.
- **B5 — offset semantics:** CodeMirror positions are UTF-16 code
  units, identical to LSP `character` units — no transcoding needed;
  the control still pins an Arabic+emoji line so a future regression
  is caught.
- **B6 — scope guard:** this slice touches only `shahin_ide/` frontend
  (`src/`, `scripts/`, `package.json`). No Rust, no compiler, no
  protocol change. It does NOT implement rename/WorkspaceEdit
  application, references UI, outline panel, or the status-bar widget
  (M3.4–M3.6 UI) — those are S5.

## 1. Contract (frozen)

### 1.1 `src/lspSession.ts` — session controller (framework-free)

- `createLspSession({ invoke, listen, workspaceDir, debounceMs? })`:
  `invoke`/`listen` are injected (`@tauri-apps/api` in the app, fakes in
  tests) so the whole controller is node-testable without Tauri.
- Lifecycle: `start()` → `lsp_start`; `stop()` → `lsp_stop`;
  `status()` → cached status value. Status events update
  `session.status ∈ {stopped, starting, ready, degraded}` and
  `session.lastLatencyMs`; a `degraded` status is surfaced verbatim —
  never translated into "no problems".
- Documents: `openDocument(path, text)` → `lsp_did_open`;
  `changeDocument(path, text)` debounced (default **300 ms**,
  injectable) → `lsp_did_change`; `closeDocument(path)` →
  `lsp_did_close`. Only the latest text per path is sent — rapid edits
  coalesce into one in-flight analysis.
- Requests: `request(method, args)` maps to the `lsp_*` commands;
  every request rejects immediately when `status !== "ready"` — it
  never queues and never hangs.
- Events: subscribes to `lsp://diagnostics` and stores diagnostics per
  URI (`session.diagnosticsFor(uri)`); `lsp://status`/`lsp://log`
  update state / append to a bounded log ring.

### 1.2 `src/shahinLsp.ts` — CodeMirror extension factories

Pure functions taking a session + a `getUri()` callback, returning CM
extensions/commands — all jsdom-testable:

- **Lint (M3.1):** `lspLint(session, getUri)` = `lintGutter()` +
  `linter(async view => …)` calling `session.request("lsp_hover"…)` —
  concretely `lsp_did_change`-fed diagnostics read from
  `session.diagnosticsFor(uri)`; LSP `range.{line,character}` (UTF-16)
  maps to `doc.line(line+1).from + character` directly. Severity
  1→Error, 2→Warning, 3→Info, 4→Hint; an empty diagnostics array
  clears the gutter.
- **Completion (M3.2):** `lspCompletion(session, getUri)` — when
  `session.status === "ready"` it calls `lsp_completion`, maps
  `CompletionItem`s to CM `Completion`s (label, kind→type, detail,
  documentation→info, `textEdit`/`insertText` honored when present,
  snippets only when the server sends `insertTextFormat: 2`);
  otherwise returns `null` so the local `completeShahin` source
  answers. `createShahinExtensions` gains an optional `{ lsp }` option:
  when a session is supplied and ready, the local source yields `null`
  (LSP replaces it); when absent/not-ready, local answers (fallback).
  No duplicate items: LSP items are returned as-is, local is fully
  suppressed while ready.
- **Hover (M3.3):** `lspHover(session, getUri)` — `hoverTooltip`
  source calling `lsp_hover`; `MarkupContent`/`MarkedString` payloads
  are converted by `markdownToSafeHtml`, which **escapes all HTML
  first** and then applies only a tiny markdown subset
  (`**bold**`, `` `code` ``, newlines→`<br>`) — raw HTML/JS can never
  reach the DOM.
- **Status plumbing (M3.6 data):** the session exposes
  `status`/`lastLatencyMs`; UI wiring is S5.

### 1.3 Wiring (minimal, honest)

- `ShahinCodeMirrorEditor` accepts an optional `lsp` prop forwarded to
  `createShahinExtensions({ lsp })`.
- `App.tsx`: creates one `LspSession` per selected workspace (lazily,
  via the real `invoke`/`listen`), calls `openDocument`/`closeDocument`
  on file open/close/switch, and feeds `changeDocument` from the
  editor's existing `onChange`. Status display wiring is S5 — this
  slice only makes the state reachable.
- `package.json`: add `@codemirror/lint` (latest 6.x compatible with
  the pinned CM 6 stack) and a `test:lsp` script chained into `test`.

## 2. Planned controls (frozen; jsdom/node; `npm test` chain)

`scripts/lsp-session.test.mjs` (node, fake invoke/listen, short
debounce) + `scripts/lsp-cm.test.mjs` (jsdom + real `EditorView`).

1. `session_start_ready_and_status_events` — start → `lsp_start`
   invoked; `lsp://status ready` event flips `session.status`.
2. `session_degraded_is_never_no_problems` — degraded event sets
   `status="degraded"` verbatim; `request()` rejects while degraded.
3. `session_request_rejects_when_not_ready` — before ready, requests
   reject immediately (no invoke sent).
4. `session_open_change_close_payloads` — didOpen/didChange/didClose
   invoke the right commands with path+text.
5. `session_debounce_coalesces_rapid_edits` — N rapid changes inside
   the window produce exactly one `lsp_did_change` with the latest
   text.
6. `session_diagnostics_stored_per_uri` — publishDiagnostics for uri A
   does not leak into uri B's `diagnosticsFor`.
7. `lint_utf16_range_on_arabic_emoji_line` — jsdom: diagnostic range on
   a line containing Arabic + emoji underlines exactly the intended
   identifier span (UTF-16 offset check).
8. `lint_severity_mapping_and_empty_clears` — 1/2/3/4 →
   error/warning/info/hint; `[]` clears gutter diagnostics.
9. `completion_lsp_replaces_local_when_ready` — fake ready session
   returning a user symbol → it appears; local keywords suppressed.
10. `completion_local_fallback_when_not_ready` — stopped session →
    local lexicon answers (`دالة` snippet present).
11. `completion_no_duplicates` — LSP items returned verbatim; local
    source contributes nothing while ready.
12. `hover_shows_type_and_sanitizes_html` — hover payload renders type
    text; a payload containing `<img onerror=…>`/`<script>` produces
    text-only DOM, no element injection.
13. `hover_returns_null_without_session` — no session → no tooltip
    source crash.

## 3. Planned mutation gate (frontend; frozen; ≥3)

Catalog: `tools/mutations/p4-s4-ide-frontend-2026-12-27.json`. The
gate's cargo runner does not apply to `.ts`/`.mjs`; mutations are run
through a small node-based check — **frozen choice:** each mutation
entry's `cargo` array is replaced by a `"node"` array executed the same
way (`["node","--experimental-strip-types","--test","scripts/<file>"]`,
cwd = `shahin_ide`), and the gate is invoked through
`vcenv-run.ps1`-equivalent env (plain node needs no VC env — the gate
itself is extended with an optional `"runner"` field defaulting to
`cargo`). Each mutation must produce ≥1 named test failure.

1. `p4s4-debounce-disabled` — `changeDocument` sends every edit
   immediately; kills control 5.
2. `p4s4-lint-offset-off-by-one` — `+ character` dropped; kills
   control 7.
3. `p4s4-hover-html-unsanitized` — markdown converter returns raw
   markup; kills control 12.
4. `p4s4-local-completion-not-suppressed` — `completeShahin` answers
   even when ready; kills control 9/11.

## 4. Full-chain and closure rules

- `npm test` (all four node suites + new `test:lsp`) green; `npm run
  build` (`tsc && vite build`) green — types must compile.
- Root compiler chain unaffected (no `src/`/`tests/` change); record
  `git status` cleanliness for compiler paths and the live21 freeze.
- `cargo test` for `src-tauri` unaffected but run once as a regression
  check (the lib is untouched; cheap incremental).
- Closure docs: `docs/compiler/RESULTS_P4_S4_IDE_FRONTEND.md` +
  `MILESTONE_P4_S4.md`, STATUS/PLAN/TODO updates, snapshot freeze
  (`diff_count=0`, same `.rs` corpus — frontend `.ts`/`.mjs` are not in
  the `.rs` corpus; the freeze additionally records the frontend file
  hashes in RESULTS §6), then commit/push under explicit authorization
  with explicit paths only.
- No threshold relaxed; measured gaps are fixed or declared.

## 5. Declared boundaries (frozen, measured; not relaxed)

- No rename/`WorkspaceEdit` application, no references view, no
  outline panel, no status-bar widget — **S5 (M3 part 2)**.
- Diagnostics come from the session's event store; the linter does not
  re-request per keystroke (server pushes on didChange).
- LSP completion `filterText`/`sortText` honored when present;
  `command`/`additionalTextEdits` are carried but not executed.
- Hover renders a sanitized subset of markdown — no full GFM.
- `getUri()` supplies the workspace-relative path; URI percent-encoding
  stays a backend boundary (not decoded — same as S3).
- Windows measured; jsdom is the DOM oracle, not a real webview.
- P4 and P5 remain open; `CAUTION` remains.
