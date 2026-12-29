# MILESTONE — P4/S5: IDE frontend part 2 (M3.4–M3.7)

**Date:** 2026-12-29 · **Status:** closed by measurement (jsdom/node
oracle + mutation gate) · **Prereg:**
`docs/compiler/AO-P4-S5-IDE-FRONTEND-2-PREREG-01.md` (SHA-256
`CF4AA37E1806C69DC10E7F69E262087755B21DD7563CAA06DCC1D5A61B37A44F`)

## Delivered

- **M3.4 navigation** — F12 go-to-definition (same-file select,
  cross-file `navigate`), Shift+F12 references (count + first jump),
  F2 rename via in-app dialog; WorkspaceEdit applied atomically
  (single undo) for the open document, `applyFileEdits`
  (read→apply→save, workspace-contained) for other URIs; cancel sends
  nothing.
- **M3.5 outline** — document-symbol panel under the file tree,
  800 ms debounced refresh, click-to-jump; handles nested
  `DocumentSymbol[]` and flat `SymbolInformation[]`.
- **M3.6 status bar** — `starting|ready|degraded|stopped` + last
  latency + explicit "analysis unavailable" whenever not ready.
- **M3.7** — 300 ms debounce + stale-request cancel (S4) re-measured.

## Gates

- Controls: `scripts/lsp-nav.test.mjs` **11/11**; `npm test` **71/71**;
  `tsc && vite build` green; `npm run test:tauri` 26+14 green.
- Mutation gate `tools/mutations/p4-s5-ide-frontend-2-2026-10-29.json`:
  **3/3 killed, 3/3 restored byte-identical**.
- Freeze: `%TEMP%\shahin_snap_live23_20261229` (`.rs` corpus includes
  foreign uncommitted B30 edits — see RESULTS §4/§5).

## Not done / boundaries

- No `prepareRename`; references = count + first jump (no peek
  panel); outline read-only; status bar text-only.
- **Manual E2E inside the real Tauri webview remains the M3 exit
  criterion** — jsdom is not a substitute.
- **P4 not closed** (LSP surface expansion, M6 bundling remain);
  **P5 not run**; `CAUTION — OWNERSHIP/SECURITY NOT
  PRODUCTION-READY` remains.
