# RESULTS — P4/S5 IDE frontend part 2 (IDE plan M3.4–M3.7)

**Date:** 2026-12-29 · **Slice:** P4/S5 · **Prereg:**
`docs/compiler/AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md`
(SHA-256 `CF4AA37E1806C69DC10E7F69E262087755B21DD7563CAA06DCC1D5A61B37A44F`,
frozen before production changes)

## 1. What was built

All changes inside `shahin_ide/` (compiler untouched) plus one mutation
manifest. Backend commands (`lsp_definition`, `lsp_references`,
`lsp_rename`, `lsp_symbols`) already existed from S3 — this slice is
pure frontend wiring.

### `src/lspSession.ts`

- `onStatus(cb)` — subscribes to every status transition
  (`stopped|starting|ready|degraded`) with `{state, latency_ms}`;
  returns unsubscribe. Needed because session state is mutable, not
  React state (status bar must not poll).
- `lastLatencyMs` exposed for the status bar.

### `src/shahinLsp.ts` (+~300 lines)

- `LspBinding` optional fields: `navigate`, `promptRename`, `notify`,
  `applyFileEdits` (all absent in tests that don't need them).
- `lspRangeToCm(doc, range)` — shared UTF-16 `{line,character}` →
  doc-offset mapper, same clamping rule as diagnostics.
- `parseLocation` — accepts `Location`, `Location[]`, and
  `LocationLink` (`targetUri`/`targetRange`/`targetSelectionRange`).
- **M3.4 commands** (keymap F12 / Shift+F12 / F2, only when a binding
  source is configured; each re-checks `status === "ready"`):
  - `lspGotoDefinition` — same-file → one selection transaction on the
    target range; other URI → `binding.navigate` (or `notify` when
    absent). No definition → `notify`, nothing moves.
  - `lspFindReferences` — count via `notify` + first same-file
    location selected. Declared simplification: no peek panel.
  - `lspRenameSymbol` — reads the word under the cursor
    (`wordRangeAt`, Unicode-aware), `promptRename(current)`;
    `null`/empty → **zero requests, zero dispatches**. Otherwise
    `lsp_rename` → `WorkspaceEdit.changes`: the open document's edits
    are applied as **one** `view.dispatch` (single undo restores the
    whole rename); other URIs go to `applyFileEdits` per URI, or a
    `notify` naming the file when the hook is absent.
- **M3.5 outline**: `flattenSymbols` — pure, handles both nested
  `DocumentSymbol[]` (recursive `children`, `selectionRange` preferred)
  and flat `SymbolInformation[]` (`location.range`); emits
  `{name, kind, line(1-based), character, depth}` rows; `دالة`/`داله`
  names pass through verbatim. `LSP_SYMBOL_KIND` maps all 26 kinds.
- `applyTextEditsToString(content, edits)` — pure UTF-16 line/character
  → offset application for cross-file WorkspaceEdit chunks (edits
  applied back-to-front so offsets stay valid).
- **M3.6 status**: `lspStatusText(status)` — `ready` → "LSP: جاهز";
  every other state (`stopped`, `starting`, `degraded`, `browser`)
  → explicit "التحليل غير متاح" wording. Never a clean bill.

### `src/App.tsx`

- Binding extras: `navigate` (URI → workspace-relative path →
  `handleFileSelect` then `jumpRequest` to the target line/character),
  `promptRename` (React dialog state + resolver ref — no
  `window.prompt`, WebView2 prompt is not contractual), `notify`
  (`setOutput`), `applyFileEdits` (`read_file` →
  `applyTextEditsToString` → `save_file`; refuses URIs outside the
  workspace via `workspaceRelFromUri`; skips the open document which
  the command already edited atomically).
- Outline panel under the file tree: `lsp_symbols` on file open, on
  ready-transition, and debounced 800 ms after edits; click →
  `jumpRequest`.
- Status bar: slim strip — state label (amber when unavailable),
  `latency Nms` when ready, "المعجم المحلي فقط" hint when not.
- `ShahinCodeMirrorEditor` gains `jumpRequest` prop consumed in an
  effect after the value-sync effect (lands on the fresh state when a
  file switch and a jump coincide).

## 2. Measurements

| Gate | Result |
|---|---|
| `scripts/lsp-nav.test.mjs` | **11/11** (prereg controls 1–10 + `applyTextEditsToString`/`lspRangeToCm` offsets) |
| `scripts/lsp-session.test.mjs` + `lsp-cm.test.mjs` | 15/15 (unchanged, regression) |
| `npm test` (all six suites) | **71/71** (rtl 11, ranges 13, bidi 15, lexicon 6, lsp 15, lspnav 11) |
| `npx tsc --noEmit` + `vite build` | green |
| `npm run test:tauri` | 26 unit + 14 transport green (lib untouched) |
| Mutation gate `p4-s5-ide-frontend-2-2026-10-29.json` | **killed 3/3, restored 3/3** byte-identical |

Mutation detail (`target/mutation_gate/report.json`):

- `p4s5-rename-not-atomic` — WorkspaceEdit split into N dispatches →
  `nav_rename_applies_workspace_edit_atomically` fails (one undo no
  longer restores all). KILLED.
- `p4s5-rename-cancel-still-applies` — null prompt falls through →
  `nav_rename_cancel_sends_nothing` fails. KILLED.
- `p4s5-status-ready-lies` — degraded mapped to ready →
  `status_bar_never_says_no_problems` fails. KILLED.

Test-oracle fixes during the slice (recorded honestly): three nav
assertions initially expected selection at range start while the
implementation selects the full range (head at end) — expectations
corrected to the contract, not the code. `flattenSymbols` gained
`location.range` support after the flat `SymbolInformation[]` control
exposed the gap (real fix, not a test weakening).
`lspStatusText("starting")` gained explicit "التحليل غير متاح" wording
to satisfy the never-a-clean-bill contract.

## 3. Declared limits (prereg §4, unchanged)

- No `prepareRename` round-trip (no backend command) — F2 reads the
  word under the cursor; the backend `rename` remains the authority.
- Cross-file WorkspaceEdit chunks go through `applyFileEdits`
  (read → apply → save); out-of-workspace URIs refused.
- References UI = count + first-location jump; no peek panel.
- Outline is read-only; no drag/reorder/rename-from-outline.
- Status bar is text-only; restart stays an explicit action.
- M3.7 (300 ms debounce + stale-request cancel) shipped in S4 and is
  re-measured here, not re-implemented.
- jsdom is the DOM oracle, not a real webview — **manual E2E inside
  the Tauri shell remains the M3 exit criterion**.

## 4. Concurrency note

A second agent's **B30** slice (`E30003` consumption-diagnostic
unification) has uncommitted changes in the same working tree
(`src/`, `tests/`, `TODO.md`, `docs/MASTER_EXECUTION_PLAN.md`, plus
untracked B30 files). This slice's commit uses explicit paths only
and does not include any B30 file. `TODO.md` /
`docs/MASTER_EXECUTION_PLAN.md` carry foreign uncommitted edits, so
the S5 index lines added there are left uncommitted deliberately —
they will ride with the B30 commit; `docs/compiler/STATUS.md`,
`RESULTS`, and `MILESTONE` carry the committed record.

## 5. Freeze of record

- `%TEMP%\shahin_snap_live23_20261229` +
  `%TEMP%\snap_live23_hashes_20261229.txt` — **630/630 `.rs`,
  `diff_count=0`** vs a fresh live-tree hash pass (same exclusions as
  live22; count moved 610→630 because the B30 slice added sources and
  the `test:tauri` run left additional `.build-temp` mock dirs). The
  corpus **includes the foreign uncommitted B30 `.rs` edits** noted in
  §4 — the snapshot records working-tree truth, not commit truth.
- Frontend/tooling SHA-256 at freeze:

| File | SHA-256 |
|---|---|
| `docs/compiler/AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md` | `CF4AA37E1806C69DC10E7F69E262087755B21DD7563CAA06DCC1D5A61B37A44F` |
| `shahin_ide/src/lspSession.ts` | `9E117B83EA1992208108FDCE491ADD43AA70C9B416F0839F207A04E586D8A6E8` |
| `shahin_ide/src/shahinLsp.ts` | `A3DB66DA033D4AC13BA0CB9F5C84B8EBAF82B8850F8896BAF8E1B4FBA1D7E8B6` |
| `shahin_ide/src/App.tsx` | `F4272E786C42D0366694D8DBCB1E056D0118D03B8617140C26CE5C87F36E8CE9` |
| `shahin_ide/src/ShahinCodeMirrorEditor.tsx` | `0FDD0A0F52E8D0F04F04AFA266FDC5011844284E27E0AEC952B694BB1558E126` |
| `shahin_ide/src/shahinCodeMirror.ts` | `2B272B2E4E894B79F22A0C4AE4851113C212CEE5DB35898B1012A901BB387522` |
| `shahin_ide/scripts/lsp-nav.test.mjs` | `46FF1FD0273A8DE5C7DB2A01670A07400470A68BEA951EFD20EB732143C9FA35` |
| `shahin_ide/package.json` | `3671F2B6E9686FD95E2ED99E7538D467D1614C057B8AA58DF60B2CCC706B651F` |
| `tools/mutations/p4-s5-ide-frontend-2-2026-10-29.json` | `F56FEC71C2B4B392C799AAABA4C5D8E78765536911F69E8DC79DADBC1E08EB02` |

## 6. Status

- **P4 is not closed** — remaining: LSP surface expansion beyond the
  document methods, M6 bundling, and the manual Tauri E2E exit check.
- **P5 re-certification has not run**; commits after `9d9056f9`
  (POSIX port `f684b8d5`, S4 `002df115`, this slice) are unattested.
- **`CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains.**
