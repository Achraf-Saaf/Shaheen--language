# AO-P4-S5 — IDE frontend part 2 (IDE plan M3.4–M3.7) — PREREGISTRATION

**Date:** 2026-10-29 · **Status:** FROZEN before any production change
**Slice:** P4/S5 = IDE milestone **M3 part 2** — navigation
(go-to-definition / references / rename), document-symbol outline,
status bar, and the M3.7 debounce gate (already shipped in S4;
re-measured here).

This document freezes scope, contracts, controls, mutation plan, and
declared boundaries **before** implementation. Anything measured
after freeze that differs is recorded as a defect/gap, not silently
absorbed.

## 0. Baseline (measured before freeze)

- `npm test` in `shahin_ide`: **60/60** (rtl 11, ranges 13, bidi-cm
  15, lexicon 6, lsp 15). `npm run build` (`tsc && vite build`)
  green. `npm run test:tauri`: 26 unit + 14 transport green.
- Backend (S3, shipped): twelve `lsp_*` commands including
  `lsp_definition`, `lsp_references`, `lsp_rename`, `lsp_symbols`;
  events `lsp://diagnostics|status|log|notification`.
- `src/lsp_server.rs` verified: `handle_rename` returns
  `WorkspaceEdit{changes: {url: [TextEdit]}}` and **fails closed**
  (`-32603`) on an unparseable edit URI — the D7 synthetic
  `file:///input.sha` fallback no longer exists (fixed in S1).
  `handle_document_symbols` returns `DocumentSymbolResponse::Nested`.
- There is **no** `lsp_prepare_rename` command — prepare-rename is
  out of scope (declared boundary §5).
- `@tauri-apps/plugin-dialog` `confirm` is already used in `App.tsx`;
  `window.prompt` is NOT relied upon (WebView2 prompt support is
  not contractual) — rename uses an in-app React dialog.

## 1. Frozen contract

### 1.1 `src/lspSession.ts` additions

- `onStatus(cb)` — fires after every status transition
  (`stopped|starting|ready|degraded`) with `{state, latency_ms}`;
  returns unsubscribe. Needed so the status bar re-renders without
  polling (session state is mutable, not React state).

### 1.2 `src/shahinLsp.ts` additions

- `LspBinding` gains **optional** fields (all absent in tests that
  don't need them):
  - `navigate?: (uri: string, range: LspRange) => void` — cross-file
    go-to-definition hand-off (same-file navigation stays inside the
    editor).
  - `promptRename?: (current: string) => Promise<string | null>` —
    resolves the new identifier, `null` = cancel.
  - `notify?: (message: string) => void` — user-facing status text.
  - `applyFileEdits?: (uri: string, edits: LspTextEdit[]) => Promise<void>`
    — WorkspaceEdit changes for documents other than the open one.
- Commands (exported for tests + keymap):
  - `lspGotoDefinition` — F12 / Mod-Click: `lsp_definition` →
    `Location{uri,range}`; same URI → single selection transaction;
    other URI → `binding.navigate` (or `notify` when absent).
  - `lspFindReferences` — Shift+F12: `lsp_references` → count +
    first same-file location selected; `notify` reports the total.
  - `lspRenameSymbol` — F2: reads the identifier under the cursor,
    `promptRename(current)`; `null` → **no request, no dispatch**
    (cancellation changes nothing); otherwise `lsp_rename` →
    `WorkspaceEdit` applied as **one** `view.dispatch` transaction
    for the current document (atomic single undo); edits for other
    URIs go to `applyFileEdits` (or `notify` when absent).
- `lspRangeToCm(doc, range)` — shared UTF-16 `{line,character}` →
  doc-offset mapper (same rule as diagnostics: `doc.line(line+1).from
  + character`, clamped).
- `flattenSymbols(symbols)` — pure: `DocumentSymbol[]` (nested) →
  flat rows `{name, kind, line, depth, selectionLine}` for the
  outline; exported for tests.
- Keymap (only when an lsp binding source is configured):
  `F12` → definition, `Shift-F12` → references, `F2` → rename.

### 1.3 `App.tsx` wiring

- `lspBindingRef` binding gains: `navigate` (uri→workspace path →
  `handleFileSelect` + `jumpRequest`), `promptRename` (React dialog
  state + resolver), `notify` (`setOutput`), `applyFileEdits`
  (`read_file` → apply edits → `save_file`; same containment rules
  as S3 — URI must resolve inside the workspace).
- Outline panel: symbols fetched via `lsp_symbols` on file open and
  debounced (~800 ms) after edits; rendered under the file tree;
  click → `jumpRequest` → editor selects the symbol line.
- Status bar: slim strip showing `starting|ready|degraded|stopped`,
  last latency ms, and an explicit "analysis unavailable — local
  lexicon only" message whenever status ≠ ready (never "no
  problems").
- `ShahinCodeMirrorEditor` gains optional `jumpRequest` prop
  (`{line, character, nonce}`) consumed in an effect after the
  value-sync effect.

### 1.4 Controls (frozen)

`scripts/lsp-nav.test.mjs` (jsdom + real `EditorView`, fake session)
+ additions to `scripts/lsp-session.test.mjs`:

1. `nav_goto_definition_same_file_moves_cursor` — Location in the
   open doc → selection lands on the target range.
2. `nav_goto_definition_cross_file_calls_binding` — other URI →
   `binding.navigate` invoked with uri+range; no dispatch.
3. `nav_references_reports_and_selects` — locations returned →
   `notify` gets the count; first same-file location selected.
4. `nav_rename_applies_workspace_edit_atomically` — WorkspaceEdit
   with 2+ edits in the open doc → doc updated; **one** `undo`
   restores the whole original text (single transaction).
5. `nav_rename_cancel_sends_nothing` — `promptRename` → `null` →
   zero `lsp_rename` requests, doc unchanged.
6. `nav_rename_cross_file_uses_apply_file_edits` — edit for another
   URI → `applyFileEdits` called with parsed edits; current doc
   still updated atomically.
7. `nav_commands_noop_when_not_ready` — status `stopped`/`degraded`
   → commands return without any request.
8. `outline_flattens_nested_symbols` — nested `DocumentSymbol[]` →
   flat rows with correct name/line/depth; `دالة`/`داله` names pass
   through verbatim.
9. `status_onStatus_fires_on_transitions` — session emits status
   events to subscribers; unsubscribe stops delivery.
10. `status_bar_never_says_no_problems` — status text mapping:
    degraded/stopped → "analysis unavailable" wording, never a
    clean bill.

## 2. Mutation gate (frozen; ≥3)

Manifest `tools/mutations/p4-s5-ide-frontend-2-2026-10-29.json`,
`runner:"node"` entries as in S4:

1. `p4s5-rename-not-atomic` — WorkspaceEdit applied as N separate
   dispatches → kills control 4 (undo no longer restores all).
2. `p4s5-rename-cancel-still-applies` — `null` prompt result falls
   through to the request → kills control 5.
3. `p4s5-status-ready-lies` — status mapping reports degraded as
   ready → kills control 10.

## 3. Full-chain and closure rules

- `npm test` green (all suites + `test:lsp` + `test:lspnav`),
  `npm run build` green.
- `npm run test:tauri` regression once (lib untouched).
- Root compiler untouched; `live22` remains the `.rs` record — a
  `live23` freeze is taken at closure anyway (same corpus rule).
- Closure docs: `RESULTS_P4_S5_IDE_FRONTEND_2.md` +
  `MILESTONE_P4_S5.md`, STATUS/PLAN/TODO updates, commit/push under
  explicit authorization with explicit paths only.
- No threshold relaxed; measured gaps fixed or declared.

## 4. Declared boundaries (frozen)

- No `prepareRename` round-trip (no backend command) — F2 reads the
  word under the cursor directly; backend `rename` remains the
  authority on whether the position is renameable (returns `null` →
  `notify`, nothing applied).
- Cross-file `WorkspaceEdit` chunks go through `applyFileEdits`
  (read → apply → save); a URI outside the workspace is refused.
- References UI = count + first-location jump (no peek panel) —
  declared simplification, not a hidden gap.
- Outline is read-only navigation; no drag/reorder/rename-from-
  outline.
- Status bar is text-only; no clickable restart button (restart
  stays an explicit developer action per S3 contract).
- M3.7 was delivered in S4 (300 ms debounce + stale cancellation);
  this slice re-measures it, it is not re-implemented.
- Manual E2E in the Tauri shell remains owed for the **M3 exit**
  criterion (type error + ownership error + valid program, no
  duplicate diagnostics) — jsdom is not a substitute.
- **P4 and P5 remain open; `CAUTION` remains.**
