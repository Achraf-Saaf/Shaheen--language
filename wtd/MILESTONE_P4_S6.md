# MILESTONE — P4/S6: LSP surface expansion 1 (prepareRename end-to-end)

**Date:** 2026-12-29 · **Status:** closed by measurement · **Prereg:**
`docs/compiler/AO-P4-S6-LSP-SURFACE-1-PREREG-01.md` (SHA-256
`77AC65DB046E036986AECB2622885E8BE00D7AB7D59DDCB6B918031CA420ADA5`)

## Delivered

- `renameProvider` honestly advertises `prepareProvider: true`.
- `LspManager::prepare_rename` + `lsp_prepare_rename` Tauri command
  (13 `lsp_*` commands).
- F2 rename now pre-checks `textDocument/prepareRename`: null/error →
  notify + abort before prompting; success → selects the authoritative
  range and prefills the dialog.
- S1 capability pin updated to the options-object shape.

## Gates

- `p4_s6_prepare_rename_controls` **4/4** debug + release;
  neighbors `p4_s1` 19/19, `dx7` 16/16, `lsp_transport` **15/15**.
- `npm test` **74/74**; `tsc && vite build` green.
- Mutation gate: **3/3 killed, 3/3 restored byte-identical**.
- Full debug/release chains + freeze `live24`: see RESULTS §5.

## Boundaries

- prepareRename advisory only; rename remains the authority.
- No new LSP methods advertised without a real implementation + gate.
- **P4 not closed; `CAUTION` remains.**
